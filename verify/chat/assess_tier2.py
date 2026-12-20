#!/usr/bin/env python3
"""Assess one Tier 2 chat run (any cell). Reads OUTDIR/rec/requests.jsonl (written by mock_model.py) and the data folder of the run.
Usage: assess_tier2.py CELL OUTDIR --data-dir DIR [--baseline ASSESS_JSON_OF_AB] [--exit-code N] [--final-text FILE] [--archive DEST]
Checks (each prints PASS or FAIL):
  S1 the script ran to its end: the final request got the final answer, no `missing` decision
  S2 the four tool results arrived in order list, read, propose, create (as the host sent them back to the model)
  S3 each result is ok:true and carries its expected facts
  S4 exactly two inbox files exist, and no folder with `${` in its name exists under the data folder
  S5 (with --baseline) the four normalised results equal the baseline cell's
Normalising: unwrap an MCP content array {"content":[{"type":"text","text":...}],"isError":...} (Mercury sends results so; the count and the isError values go to assess.json), remove the host's <untrusted_tool_result> envelope when present (stock Hermes adds it to MCP results; the count goes to assess.json), unwrap {"result": "<json text>"}, parse JSON, drop the `updated` text of listed boards (it depends on the time zone and is checked by the oracle)."""
import argparse, json, os, re, shutil, sys
from pathlib import Path

ap = argparse.ArgumentParser(); ap.add_argument("cell"); ap.add_argument("outdir"); ap.add_argument("--data-dir", required=True)
ap.add_argument("--baseline"); ap.add_argument("--exit-code", type=int, default=None); ap.add_argument("--final-text"); ap.add_argument("--archive")
a = ap.parse_args()
out = Path(a.outdir); rec = out / "rec"
req_file = rec / "requests.jsonl"   # missing when no request ever reached the mock (for example the host could not start): an empty run that fails S1
rows = [json.loads(l) for l in req_file.read_text().splitlines() if l.strip()] if req_file.exists() else []
rows.sort(key=lambda r: r["i"])
checks = []


def check(name, ok, detail=""):
    checks.append({"name": name, "ok": bool(ok), "detail": "" if ok else str(detail)[:300]})
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else " :: " + str(detail)[:300]), flush=True)


ENVELOPE = re.compile(r"\A<untrusted_tool_result source=\"[^\"]*\">\n.*?\n\n(.*)\n</untrusted_tool_result>\Z", re.S)
enveloped = []
mcp_content = []   # results that the host sent as an MCP content array (Mercury does)
is_error_flags = []


def unwrap(text):
    """text -> parsed JSON value (or the raw text). Removes the host's <untrusted_tool_result> envelope (stock Hermes adds it to MCP results), then unwraps {"result": "<json>"} once."""
    if isinstance(text, str):
        m = ENVELOPE.match(text)
        if m:
            enveloped.append(1)
            text = m.group(1)
    try:
        v = json.loads(text)
    except (ValueError, TypeError):
        return text
    if (isinstance(v, dict) and set(v) <= {"content", "isError"} and isinstance(v.get("content"), list) and v["content"]
            and all(isinstance(i, dict) and i.get("type") == "text" for i in v["content"])):
        mcp_content.append(1)
        is_error_flags.append(bool(v.get("isError")))
        inner = "".join(str(i.get("text", "")) for i in v["content"])
        try:
            return json.loads(inner)
        except ValueError:
            return inner
    if isinstance(v, dict) and set(v) == {"result"} and isinstance(v["result"], str):
        try:
            return json.loads(v["result"])
        except ValueError:
            return v["result"]
    return v


def normalise(v):
    if isinstance(v, dict):
        return {k: normalise(x) for k, x in v.items() if k != "updated"}
    if isinstance(v, list):
        return [normalise(x) for x in v]
    return v


# pair each tool decision with the result that the host sent back in the next request
results = {}
for k in range(1, len(rows)):
    dec = rows[k - 1]["decision"]
    tool = dec.get("inner") or dec.get("name") or ""
    m = re.search(r"whiteboard_(list|read|propose|create)$", tool)
    if m and dec.get("kind") == "call":
        results[m.group(1)] = rows[k]["last_tool_result"]
last = rows[-1] if rows else {}
check("S1 the script ran to its end (final answer given, nothing missing)", last.get("kind") == "final" and not any(r["kind"] == "missing" for r in rows), "kinds=%s" % [r["kind"] for r in rows])
if a.exit_code is not None:
    check("S1b the host command exited 0", a.exit_code == 0, a.exit_code)
if a.final_text:
    check("S1c the final text reached the user output", "Done. I called list, read, propose and create." in Path(a.final_text).read_text(), Path(a.final_text).read_text()[-200:])
check("S2 four results came back, in the order list, read, propose, create", list(results) == ["list", "read", "propose", "create"], list(results))
P = {k: unwrap(v) for k, v in results.items()}
def get(k):
    v = P.get(k)
    return v if isinstance(v, dict) else {}

check("S3a list: ok true, one board plan1 named Plan with 1 note", get("list").get("ok") is True and [b.get("board") for b in get("list").get("boards", [])] == ["plan1"] and (get("list").get("boards") or [{}])[0].get("notes") == 1, P.get("list"))
check("S3b read: ok true, board plan1, the note n1 with text hello", get("read").get("ok") is True and get("read").get("board") == "plan1" and any(n.get("id") == "n1" and n.get("text") == "hello" for n in get("read").get("notes", [])), P.get("read"))
check("S3c propose: ok true, one note sent", get("propose").get("ok") is True and get("propose").get("sent", {}).get("notes") == 1, P.get("propose"))
check("S3d create: ok true, name Retro, 2 sections", get("create").get("ok") is True and get("create").get("name") == "Retro" and get("create").get("sections") == 2, P.get("create"))
data = Path(a.data_dir)
inbox = sorted(p.name for p in (data / "inbox").glob("*")) if (data / "inbox").exists() else []
stray = [str(p) for p in data.parent.parent.rglob("*") if p.is_dir() and "${" in p.name]
check("S4a exactly two inbox files (one from propose, one from create)", len(inbox) == 2, inbox)
check("S4b no folder with `${` in its name under the run's home", not stray, stray[:3])
norm = {k: normalise(v) for k, v in P.items()}
summary = {"cell": a.cell, "results_in_host_envelope": len(enveloped), "results_in_mcp_content": len(mcp_content), "is_error_flags": is_error_flags, "checks": checks, "normalised_results": norm, "n_requests": len(rows), "inbox": inbox}
if a.baseline:
    base = json.loads(Path(a.baseline).read_text())["normalised_results"]
    diff = [k for k in ("list", "read", "propose", "create") if norm.get(k) != base.get(k)]
    check("S5 the four normalised results equal the baseline cell's", not diff, "differs: %s" % diff)
    summary["checks"] = checks
(out / "assess.json").write_text(json.dumps(summary, indent=1, ensure_ascii=False))
ok = all(c["ok"] for c in checks)
print("%d of %d checks passed" % (sum(c["ok"] for c in checks), len(checks)))
if a.archive:
    dest = Path(a.archive); dest.mkdir(parents=True, exist_ok=True)
    for name in ("run.json", "hermes.stdout", "hermes.stderr", "assess.json", "mock.stderr"):
        if (out / name).exists():
            shutil.copy2(out / name, dest / name)
    shutil.copytree(rec, dest / "rec", dirs_exist_ok=True)
    (dest / "data-tree.txt").write_text("\n".join(sorted(str(p.relative_to(data)) for p in data.rglob("*"))) + "\n")
sys.exit(0 if ok else 1)
