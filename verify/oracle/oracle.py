#!/usr/bin/env python3
"""Differential oracle for whiteboard-rs.
It calls the REAL Python tools (REF_DIR/tools.py and store.py) and a candidate MCP server (any command) with the same arguments on identical
fixture folders, then compares (1) the parsed JSON result, (2) the folder tree and the JSON files that the call leaves behind,
(3) the protocol behaviour. Cases have a class: P (parity: result and files must equal), R (RAISE row: Python raises; the candidate must give isError true, leave the same tree and stay alive)
and N (no-panic: the server must answer, stay alive and exit 0 at end of input; if Python raised, an isError result is a soft point).
Usage: oracle.py --server CMD [--ref DIR] [--out results.json] [--only SUBSTR]      (CMD is split like a shell line)
Exit code 0 when every hard check passes."""
import argparse, json, os, queue, re, shlex, shutil, subprocess, sys, tempfile, threading, time, types, importlib.util

HERE = os.path.dirname(os.path.abspath(__file__))
ID_RE = re.compile(r"^w[0-9a-f]{12}$")
PROTO = ("2025-06-18", "2025-03-26", "2024-11-05")
ALLOW_FLAG = False   # set by --allow-iserror-on-ok-false; off by default


def is_ok_false(text):
    try: v = json.loads(text)
    except ValueError: return False
    return isinstance(v, dict) and v.get("ok") is False


# ---------------------------------------------------------------- the reference (real Python)
def load_ref(ref_dir):
    pkg = types.ModuleType("wbref"); pkg.__path__ = [ref_dir]; sys.modules["wbref"] = pkg
    fol = types.ModuleType("wbref.follow"); fol.root_chat = lambda s: s if isinstance(s, str) and s else ""; sys.modules["wbref.follow"] = fol
    out = {}
    for name in ("store", "tools"):
        spec = importlib.util.spec_from_file_location("wbref." + name, os.path.join(ref_dir, name + ".py"))
        mod = importlib.util.module_from_spec(spec); sys.modules["wbref." + name] = mod; spec.loader.exec_module(mod); out[name] = mod
    return out["store"], out["tools"]


# ---------------------------------------------------------------- fixtures
def board(bid, name, **kw):
    b = {"id": bid, "name": name, "layout": "columns", "updatedAt": 1700000000000,
         "sections": [{"title": "Todo"}, {"title": "Doing"}, {"title": "Done"}],
         "notes": [{"id": "n1", "text": "First", "section": "Todo"}, {"id": "n2", "text": "Second", "section": "Doing", "owner": "Ana", "due": "2026-01-02", "action": True},
                   {"id": "n3", "text": "Third", "section": "Done"}, {"id": "n4", "text": "Fourth"}, {"id": 5, "text": "Numeric id"}]}
    b.update(kw)
    return b


STD_BOARDS = [
    ("alpha.json", board("alpha", "Alpha Plan", layout="route", updatedAt=1700000000000, chat="chatA")),
    ("beta-2.json", board("beta-2", "Beta retro", updatedAt=1700000005000)),
    ("gamma.json", board("gamma", "alpha extra", updatedAt=1699999999999)),
    ("delta.json", board("delta", "  Padded Name  ", updatedAt=1700000005000)),            # ties with beta-2
    ("weird.json", board("other-id", "Weird File", updatedAt=1600000000000)),               # id differs from file name
    ("noid.json", {"name": "No id", "notes": []}),                                          # skipped by all(), found by file name
    ("broken.json", "{not json"),                                                           # skipped
    ("listfile.json", [1, 2, 3]),                                                           # skipped
    ("zz.json", board("zz", "Zażółć 🐘 gęślą", updatedAt=1700000001500, notes=[{"id": "u1", "text": "naïve\x1ctext\u3000x"}])),
    ("noupd.json", board("noupd", "No stamp", updatedAt=None)),
]
VARIANTS = ("none", "off", "on-empty", "on-std", "unknown-std")


def write_json(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(value if isinstance(value, str) else json.dumps(value, ensure_ascii=False))


def make_home(root, variant, boards=None, inbox_n=0):
    home = os.path.join(root, "home"); data = os.path.join(home, "plugin-data", "whiteboard")
    os.makedirs(home, exist_ok=True)
    if variant in ("off", "on-empty", "on-std"):
        write_json(os.path.join(data, "sharing.json"), {"on": variant != "off", "at": 1.0})
    if variant in ("on-std", "unknown-std", "off"):
        for fn, val in (STD_BOARDS if boards is None else boards):
            write_json(os.path.join(data, "boards", fn), val)
    for i in range(inbox_n):
        p = os.path.join(data, "inbox", "w%012x.json" % (i + 1))
        write_json(p, {"id": "w%012x" % (i + 1), "kind": "proposal"})
        os.utime(p, (1_000_000 + i, 1_000_000 + i))
    return home


def snapshot(home):
    data = os.path.join(home, "plugin-data", "whiteboard"); snap = {}
    if not os.path.isdir(data):
        return snap
    pre = set()
    for dp, dn, fn in os.walk(data):
        rel = os.path.relpath(dp, data)
        snap[("dir", "." if rel == "." else rel)] = None
        for f in fn:
            p = os.path.join(dp, f); r = os.path.relpath(p, data); raw = open(p, "rb").read().decode("utf-8", "replace")
            try: val = json.loads(raw)
            except ValueError: val = "RAW:" + raw
            snap[("file", r)] = val
    return snap


def normalise(snap, pre_names):
    """Replace each NEW inbox file (random name) by a shape check; keep everything else as it is."""
    out, problems = {}, []
    for (kind, rel), val in snap.items():
        base = os.path.basename(rel)
        if kind == "file" and rel.startswith("inbox") and base not in pre_names:
            stem = base[:-5] if base.endswith(".json") else base
            if not ID_RE.match(stem): problems.append("new inbox file name %r is not w+12 hex" % base)
            if not isinstance(val, dict): problems.append("new inbox file is not an object"); continue
            if val.get("id") != stem: problems.append("entry id %r differs from file name" % val.get("id"))
            at = val.get("at")
            if not isinstance(at, (int, float)) or abs(at - time.time()) > 120: problems.append("entry 'at' is not a recent number: %r" % (at,))
            val = {k: v for k, v in val.items() if k not in ("id", "at")}
            out[("file", "inbox/<NEW>")] = val
        else:
            out[(kind, rel)] = val
    return out, problems


# ---------------------------------------------------------------- the candidate (MCP over stdio)
class Server:
    def __init__(self, cmd, env):
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=True, bufsize=1)
        self.q = queue.Queue(); self.err = []
        threading.Thread(target=lambda: [self.q.put(l) for l in self.p.stdout], daemon=True).start()
        threading.Thread(target=lambda: [self.err.append(l) for l in self.p.stderr], daemon=True).start()
        self.n = 0

    def send_raw(self, text):
        try:
            self.p.stdin.write(text + "\n"); self.p.stdin.flush()
        except (BrokenPipeError, OSError):
            self.broken = True

    def request(self, method, params=None, timeout=15):
        self.n += 1; rid = self.n
        self.send_raw(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method, "params": params if params is not None else {}}))
        if getattr(self, "broken", False): return None
        deadline = time.time() + timeout
        while True:
            try: line = self.q.get(timeout=max(0.05, deadline - time.time()))
            except queue.Empty: return None
            try: msg = json.loads(line)
            except ValueError: continue
            if msg.get("id") == rid: return msg

    def notify(self, method, params=None):
        self.send_raw(json.dumps({"jsonrpc": "2.0", "method": method, "params": params or {}}))

    def handshake(self):
        r = self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "oracle", "version": "1"}})
        self.notify("notifications/initialized")
        return r

    def close(self, wait=5):
        try: self.p.stdin.close()
        except Exception: pass
        try: code = self.p.wait(timeout=wait)
        except subprocess.TimeoutExpired:
            self.p.kill(); code = "timeout"
        time.sleep(0.05)
        return code, "".join(self.err)


def run_candidate(cmd, home, tz, tool, args, extra_env=None):
    env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HERMES_HOME": home, "TZ": tz, "HOME": home, "LANG": "C.UTF-8"}
    env.update(extra_env or {})
    s = Server(cmd, env)
    try:
        if s.handshake() is None: return {"dead": True, "why": "no reply to initialize", "stderr": s.close()[1][-300:]}
        r = s.request("tools/call", {"name": tool, "arguments": args})
        alive = s.request("ping") is not None
    finally:
        code, err = s.close()
    return {"reply": r, "alive": alive, "exit": code, "stderr": err}


# ---------------------------------------------------------------- the cases
def cases():
    C = []
    def add(name, tool, args, klass="P", variant="on-std", tz="UTC", inbox_n=0, boards=None, **kw):
        C.append(dict(name=name, tool=tool, args=args, klass=klass, variant=variant, tz=tz, inbox_n=inbox_n, boards=boards, **kw))
    # ---- list
    for v in VARIANTS: add("list/" + v, "whiteboard_list", {}, variant=v)
    add("list/extra-args", "whiteboard_list", {"x": 1, "board": "alpha"})
    add("list/tz-kuala-lumpur", "whiteboard_list", {}, tz="Asia/Kuala_Lumpur", need_tz=True)
    add("list/tz-new-york", "whiteboard_list", {}, tz="America/New_York", need_tz=True)
    many = [("b%02d.json" % i, board("b%02d" % i, "Board %d" % i, updatedAt=1700000000000 + i, sections=[{"title": "S%d" % j} for j in range(25)])) for i in range(12)]
    add("list/many-sections-cut-at-20", "whiteboard_list", {}, boards=many)
    add("list/negative-stamp", "whiteboard_list", {}, boards=[("n.json", board("n", "Neg", updatedAt=-1500))])
    add("list/zero-and-false-stamp", "whiteboard_list", {}, boards=[("a.json", board("a", "A", updatedAt=0)), ("b.json", board("b", "B", updatedAt=False)), ("c.json", board("c", "C", updatedAt="")), ("d.json", board("d", "D"))])
    add("list/notes-is-string", "whiteboard_list", {}, klass="N", boards=[("s.json", board("s", "S", notes="abc"))])
    add("list/empty-notes-and-sections", "whiteboard_list", {}, boards=[("e.json", {"id": "e", "name": "E", "sections": [], "notes": []}), ("f.json", {"id": "f"})])
    add("list/section-not-object", "whiteboard_list", {}, klass="R", boards=[("x.json", board("x", "X", sections=["a", "b"]))])
    add("list/stamp-is-string", "whiteboard_list", {}, klass="R", boards=[("x.json", board("x", "X", updatedAt="soon"))])
    add("list/stamp-huge", "whiteboard_list", {}, klass="N", boards=[("x.json", board("x", "X", updatedAt=1e30))])
    add("list/float-stamp", "whiteboard_list", {}, klass="N", boards=[("x.json", board("x", "X", updatedAt=1700000000123.9))])
    add("list/stamp-is-list", "whiteboard_list", {}, klass="R", boards=[("x.json", board("x", "X", updatedAt=[1]))])
    add("list/stamp-is-object", "whiteboard_list", {}, klass="R", boards=[("x.json", board("x", "X", updatedAt={"a": 1}))])
    # a bad stamp only matters when all() runs: reading by id returns before all(); reading by name runs all()
    bad = [("x.json", board("x", "Xname", updatedAt="soon")), ("y.json", board("y", "Yname"))]
    add("read/bad-stamp-by-id-returns-early", "whiteboard_read", {"board": "y"}, boards=bad)
    add("read/bad-stamp-by-name-raises", "whiteboard_read", {"board": "Yname"}, klass="R", boards=bad)
    add("read/no-boards-dir-bad-stamp-no-match", "whiteboard_read", {"board": "zzz"}, klass="R", boards=bad)
    # ---- read
    refs = ["alpha", "Alpha Plan", "ALPHA PLAN", "alpha p", "beta", "bet", "Be", "", "  alpha  ", "weird", "other-id", "noid", "No id", "zz", "Zażółć", "zażółć 🐘 g", "padded", "padded name", "../alpha", "alpha.json", "a" * 70, "NOPE"]
    for i, r in enumerate(refs): add("read/ref-%02d" % i, "whiteboard_read", {"board": r})
    for v in ("none", "off", "on-empty", "unknown-std"): add("read/variant-" + v, "whiteboard_read", {"board": "alpha"}, variant=v)
    for nm, val in (("missing", None), ("null", "NULL"), ("int", 5), ("zero", 0), ("true", True), ("false", False), ("empty-list", []), ("empty-obj", {})):
        add("read/board-" + nm, "whiteboard_read", {} if val is None else {"board": None if val == "NULL" else val})
    add("read/board-list", "whiteboard_read", {"board": ["alpha"]}, klass="N")
    add("read/board-object", "whiteboard_read", {"board": {"id": "alpha"}}, klass="N")
    add("read/board-float", "whiteboard_read", {"board": 1.5}, klass="N")
    add("read/no-boards-dir-names-list", "whiteboard_read", {"board": "x"}, variant="on-empty")
    # ---- propose
    ok = {"board": "alpha", "summary": "Do things"}
    def P(name, **kw): add("propose/" + name, "whiteboard_propose", dict(ok, **kw.pop("a")), **kw)
    for v in ("none", "off", "on-empty", "unknown-std"): add("propose/variant-" + v, "whiteboard_propose", dict(ok, notes=[{"text": "x", "reason": "y"}]), variant=v)
    add("propose/no-board", "whiteboard_propose", {"board": "nope", "summary": "s", "notes": [{"text": "x", "reason": "y"}]})
    add("propose/no-summary", "whiteboard_propose", {"board": "alpha", "notes": [{"text": "x", "reason": "y"}]})
    add("propose/blank-summary", "whiteboard_propose", {"board": "alpha", "summary": " \t\u3000\x1c ", "notes": [{"text": "x", "reason": "y"}]})
    add("propose/nothing", "whiteboard_propose", dict(ok))
    add("propose/nothing-empty-lists", "whiteboard_propose", dict(ok, notes=[], groups=[], actions=[], results=[], status=[]))
    P("note-ok", a={"notes": [{"text": "Buy milk", "reason": "needed", "section": "todo", "sticker": "coffee"}]})
    P("note-no-reason", a={"notes": [{"text": "x"}]})
    P("note-empty-text", a={"notes": [{"text": "  ", "reason": "r"}]})
    P("note-bad-section", a={"notes": [{"text": "x", "reason": "r", "section": "Nowhere"}]})
    P("note-bad-sticker", a={"notes": [{"text": "x", "reason": "r", "sticker": "unicorn"}]})
    P("note-not-object", a={"notes": ["x", 3, None, [1], {}]})
    P("note-long-text-cut-280", a={"notes": [{"text": "é" * 300, "reason": "r" * 400}]})
    P("note-emoji-cut-280", a={"notes": [{"text": "🐘" * 290 + "tail", "reason": "r"}]})
    P("note-whitespace-kinds", a={"notes": [{"text": "a\x1cb\x1dc\x1ed\x1fe\u00a0f\u2003g\u3000h\u0085i\u2028j\tk\nl\rm\x0bn\x0co", "reason": " \x1f r \x1c "}]})
    P("note-numeric-text", a={"notes": [{"text": 12, "reason": 0}, {"text": True, "reason": "r"}, {"text": False, "reason": "r"}]})
    P("note-null-fields", a={"notes": [{"text": None, "reason": None, "section": None, "sticker": None}]})
    P("notes-21", a={"notes": [{"text": "n%d" % i, "reason": "r"} for i in range(21)]})
    P("notes-20", a={"notes": [{"text": "n%d" % i, "reason": "r"} for i in range(20)]})
    P("notes-is-string", a={"notes": "abc"}, klass="N")
    P("notes-is-object", a={"notes": {"text": "x"}}, klass="N")
    P("notes-is-zero", a={"notes": 0})
    P("group-ok", a={"groups": [{"title": "G", "notes": ["n1", "n2"], "reason": "r", "sticker": "star"}]})
    P("group-one-id", a={"groups": [{"title": "G", "notes": ["n1"], "reason": "r"}]})
    P("group-missing-id", a={"groups": [{"title": "G", "notes": ["n1", "zzz"], "reason": "r"}]})
    P("group-numeric-ids", a={"groups": [{"title": "G", "notes": [5, "n1"], "reason": "r"}]})
    P("group-empty-ids-dropped", a={"groups": [{"title": "G", "notes": ["", "n1", "", "n2"], "reason": "r"}]})
    P("group-no-title", a={"groups": [{"notes": ["n1", "n2"], "reason": "r"}]})
    P("group-no-reason", a={"groups": [{"title": "G", "notes": ["n1", "n2"]}]})
    P("group-bad-sticker", a={"groups": [{"title": "G", "notes": ["n1", "n2"], "reason": "r", "sticker": "x"}]})
    P("group-ids-cut-at-24", a={"groups": [{"title": "G", "notes": ["n1", "n2"] * 20, "reason": "r"}]}, boards=[("alpha.json", board("alpha", "A"))])
    P("group-not-object", a={"groups": [1, "x"]})
    P("groups-9", a={"groups": [{"title": "G%d" % i, "notes": ["n1", "n2"], "reason": "r"} for i in range(9)]})
    P("action-ok", a={"actions": [{"text": "Call Ana", "owner": "Ana", "due": "Friday", "section": "doing", "reason": "r"}]})
    P("action-long-owner-due", a={"actions": [{"text": "t", "owner": "o" * 60, "due": "d" * 60, "reason": "r"}]})
    P("action-bad-section", a={"actions": [{"text": "t", "section": "zzz", "reason": "r"}]})
    P("action-no-reason", a={"actions": [{"text": "t"}]})
    P("actions-11", a={"actions": [{"text": "t%d" % i, "reason": "r"} for i in range(11)]})
    P("result-ok", a={"results": [{"note": "n2", "headline": "H" * 100, "text": "  body  ", "reason": "r"}]})
    P("result-text-cut-1500", a={"results": [{"note": "n1", "text": "x" * 1600, "reason": "r"}]})
    P("result-unknown-note", a={"results": [{"note": "zzz", "text": "t", "reason": "r"}]})
    P("result-numeric-note", a={"results": [{"note": 5, "text": "t", "reason": "r"}]})
    P("result-empty-text", a={"results": [{"note": "n1", "text": "   ", "reason": "r"}]})
    P("result-no-reason", a={"results": [{"note": "n1", "text": "t"}]})
    P("result-notetext-cut", a={"results": [{"note": "n1", "text": "t", "reason": "r"}]}, boards=[("alpha.json", board("alpha", "A", notes=[{"id": "n1", "text": "w " * 100}]))])
    P("results-11", a={"results": [{"note": "n1", "text": "t", "reason": "r"}] * 11})
    P("status-refused", a={"status": [{"note": "n1", "state": "doing"}]})
    P("status-with-notes-refused", a={"status": [{"note": "n1", "state": "doing"}], "notes": [{"text": "x", "reason": "r"}]})
    P("status-21", a={"status": [{"note": "n1", "state": "done"}] * 21})
    P("mixed-valid", a={"notes": [{"text": "a", "reason": "r"}], "groups": [{"title": "G", "notes": ["n1", "n3"], "reason": "r"}], "actions": [{"text": "b", "reason": "r"}], "results": [{"note": "n4", "text": "t", "reason": "r"}]})
    P("mixed-many-problems", a={"notes": [{"text": ""}] * 12, "groups": [{}] * 5, "actions": [1] * 5})
    P("board-by-name", a={"board": "beta RETRO", "notes": [{"text": "x", "reason": "r"}]})
    P("board-ambiguous-prefix", a={"board": "alpha", "notes": [{"text": "x", "reason": "r"}]}, boards=[("a.json", board("a1", "Alpha One")), ("b.json", board("b1", "Alpha Two"))])
    P("summary-cut-200", a={"summary": "s" * 250, "notes": [{"text": "x", "reason": "r"}]})
    P("summary-numeric", a={"summary": 7, "notes": [{"text": "x", "reason": "r"}]})
    for n_pre in (0, 49, 50, 52):
        add("propose/inbox-pre-%d" % n_pre, "whiteboard_propose", dict(ok, notes=[{"text": "x", "reason": "r"}]), inbox_n=n_pre)
    P("raise-section-not-object", a={"notes": [{"text": "x", "reason": "r"}]}, klass="R", boards=[("alpha.json", board("alpha", "A", sections=["s"]))])
    P("raise-note-not-object", a={"notes": [{"text": "x", "reason": "r"}]}, klass="R", boards=[("alpha.json", board("alpha", "A", notes=["n"]))])
    P("raise-bad-stamp-by-name", a={"board": "A", "notes": [{"text": "x", "reason": "r"}]}, klass="R", boards=[("alpha.json", board("alpha", "A", updatedAt="soon"))])
    P("note-reason-numeric-list", a={"notes": [{"text": "x", "reason": [1]}]}, klass="N")
    P("note-text-float", a={"notes": [{"text": 1.5, "reason": "r"}]}, klass="N")
    P("note-text-list", a={"notes": [{"text": ["a"], "reason": "r"}]}, klass="N")
    P("board-is-list", a={"board": ["alpha"], "notes": [{"text": "x", "reason": "r"}]}, klass="N")
    P("group-notes-is-string", a={"groups": [{"title": "G", "notes": "n1n2", "reason": "r"}]}, klass="N")
    # ---- create
    sec = lambda *t: [{"title": x} for x in t]
    def Cr(cname, **kw):
        klass = kw.pop("klass", "P"); variant = kw.pop("variant", "on-std")
        add("create/" + cname, "whiteboard_create", kw, klass=klass, variant=variant)
    for v in ("none", "off", "on-empty", "unknown-std"): Cr("variant-" + v, name="N", layout="route", sections=sec("a", "b"), variant=v)
    for lay in ("route", "columns", "map"): Cr("layout-" + lay, name="Plan", layout=lay, sections=sec("A", "B", "C"))
    Cr("bad-layout", name="Plan", layout="grid", sections=sec("A", "B"))
    Cr("no-layout", name="Plan", sections=sec("A", "B"))
    Cr("no-name", layout="route", sections=sec("A", "B"))
    Cr("blank-name", name="  \u3000 ", layout="route", sections=sec("A", "B"))
    Cr("name-cut-80", name="é" * 100, layout="route", sections=sec("A", "B"))
    Cr("one-section", name="N", layout="route", sections=sec("A"))
    Cr("two-sections", name="N", layout="route", sections=sec("A", "B"))
    Cr("ten-sections", name="N", layout="route", sections=sec(*"ABCDEFGHIJ"))
    Cr("eleven-sections", name="N", layout="route", sections=sec(*"ABCDEFGHIJK"))
    Cr("sections-missing", name="N", layout="route")
    Cr("sections-string", name="N", layout="route", sections="ab")
    Cr("sections-object", name="N", layout="route", sections={"a": 1, "b": 2})
    Cr("section-not-object", name="N", layout="route", sections=["a", {"title": "B"}])
    Cr("section-no-title", name="N", layout="route", sections=[{"title": "A"}, {"label": "x"}])
    Cr("section-blank-title", name="N", layout="route", sections=[{"title": "A"}, {"title": " "}])
    Cr("section-fields", name="N", layout="map", sections=[{"title": "T" * 100, "label": "L" * 50, "sticker": "rocket"}, {"title": "B", "sticker": "nope"}])
    Cr("notes-forms", name="N", layout="columns", sections=[{"title": "A", "notes": ["plain", {"text": "obj", "owner": "O" * 50, "due": "D" * 50, "action": 1}, {"text": ""}, {"text": "x", "action": "no"}, None, 7, {"text": "y", "action": 0}]}, {"title": "B"}])
    Cr("notes-seven-cut-to-six", name="N", layout="columns", sections=[{"title": "A", "notes": ["n%d" % i for i in range(9)]}, {"title": "B"}])
    Cr("note-text-cut-280", name="N", layout="columns", sections=[{"title": "A", "notes": ["🐘" * 300]}, {"title": "B"}])
    Cr("note-whitespace", name="N", layout="columns", sections=[{"title": "A\x1c\x1dA", "notes": ["a\x1fb\u3000c\u00a0d"]}, {"title": "B"}])
    Cr("name-numeric", name=12, layout="route", sections=sec("A", "B"))
    Cr("name-true", name=True, layout="route", sections=sec("A", "B"))
    Cr("layout-numeric", name="N", layout=1, sections=sec("A", "B"))
    Cr("sections-list-of-notes-null", name="N", layout="route", sections=[{"title": "A", "notes": None}, {"title": "B", "notes": []}])
    Cr("note-owner-list", name="N", layout="route", sections=[{"title": "A", "notes": [{"text": "x", "owner": ["a"]}]}, {"title": "B"}], klass="N")
    Cr("notes-is-object", name="N", layout="route", sections=[{"title": "A", "notes": {"text": "x"}}, {"title": "B"}], klass="N")
    for n_pre in (50, 53): add("create/inbox-pre-%d" % n_pre, "whiteboard_create", {"name": "N", "layout": "route", "sections": sec("A", "B")}, inbox_n=n_pre)
    # ---- arguments that are not an object, null arguments
    add("misc/unknown-tool-args-ignored", "whiteboard_list", {"junk": [1, 2, {"a": None}]})
    return C


# ---------------------------------------------------------------- running
def tz_available(tz):
    return os.path.exists("/usr/share/zoneinfo/" + tz)


def run_case(c, store, tools, cmd, keep):
    root = tempfile.mkdtemp(prefix="wb-oracle-"); res = {"name": c["name"], "klass": c["klass"], "ok": True, "notes": [], "soft": []}
    try:
        if c.get("need_tz") and not tz_available(c["tz"]):
            res.update(skipped=True, notes=["tz data missing for " + c["tz"]]); return res
        py_root, rs_root = os.path.join(root, "py"), os.path.join(root, "rs")
        py_home = make_home(py_root, c["variant"], c["boards"], c["inbox_n"]); rs_home = make_home(rs_root, c["variant"], c["boards"], c["inbox_n"])
        pre = set(f for _, _, fs in os.walk(os.path.join(py_home, "plugin-data")) for f in fs)
        # Python reference
        os.environ["HERMES_HOME"] = py_home; os.environ["TZ"] = c["tz"]; time.tzset()
        py_out, py_exc = None, None
        try: py_out = getattr(tools, c["tool"])(json.loads(json.dumps(c["args"])))
        except Exception as e: py_exc = type(e).__name__
        # candidate
        cand = run_candidate(cmd, rs_home, c["tz"], c["tool"], json.loads(json.dumps(c["args"])))
        if cand.get("dead"):
            res.update(ok=False, notes=["candidate: " + cand["why"] + " " + cand["stderr"]]); return res
        reply = cand["reply"]
        if reply is None: res.update(ok=False, notes=["no reply to tools/call within 15 s"]); return res
        if not cand["alive"]: res["ok"] = False; res["notes"].append("server stopped answering after the call (ping)")
        if cand["exit"] != 0: res["ok"] = False; res["notes"].append("exit code at end of input: %r (want 0)" % (cand["exit"],))
        if re.search(r"panicked|RUST_BACKTRACE|thread '.*' panicked", cand["stderr"]): res["ok"] = False; res["notes"].append("panic message on stderr")
        result = reply.get("result")
        if not isinstance(result, dict) or "error" in reply:
            res["ok"] = False; res["notes"].append("tools/call gave a JSON-RPC error or no result: %s" % json.dumps(reply)[:200]); return res
        content = result.get("content")
        text = content[0].get("text") if isinstance(content, list) and content and isinstance(content[0], dict) and content[0].get("type") == "text" else None
        if not isinstance(text, str): res["ok"] = False; res["notes"].append("result has no text content"); return res
        if c["klass"] in ("N", "R"):
            if c["klass"] == "R":
                if not py_exc: res.update(ok=False, notes=["ORACLE CASE BUG: python did not raise"]); return res
                if not result.get("isError"): res["ok"] = False; res["notes"].append("RAISE row: python raised %s, candidate must give isError true; got a normal result" % py_exc)
                a, _ = normalise(snapshot(py_home), pre); b, p2 = normalise(snapshot(rs_home), pre)
                if a != b: res["ok"] = False; res["notes"].append("RAISE row: folder tree differs after the raise: only-python=%s only-candidate=%s" % (sorted(set(a) - set(b))[:4], sorted(set(b) - set(a))[:4]))
            elif py_exc and not result.get("isError"): res["soft"].append("python raised %s, candidate returned a normal result" % py_exc)
            return res
        # class P
        if py_exc: res.update(ok=False, notes=["ORACLE CASE BUG: python raised " + py_exc]); return res
        if result.get("isError"):
            # Host semantics: some hosts flag an application error (text with ok:false) as isError. With the option, that flag alone is not a miss:
            # the content and the files are still compared below. Any other isError stays a miss.
            if not (ALLOW_FLAG and is_ok_false(text)): res["ok"] = False; res["notes"].append("candidate returned isError for a PARITY case: " + text[:120]); return res
            res["flagged"] = True
        try: got = json.loads(text)
        except ValueError: res["ok"] = False; res["notes"].append("candidate text is not JSON: " + text[:120]); return res
        want = json.loads(py_out)
        if got != want: res["ok"] = False; res["notes"].append("RESULT DIFFERS\n   want %s\n   got  %s" % (json.dumps(want, ensure_ascii=False)[:400], json.dumps(got, ensure_ascii=False)[:400]))
        a, p1 = normalise(snapshot(py_home), pre); b, p2 = normalise(snapshot(rs_home), pre)
        for p in p2: res["ok"] = False; res["notes"].append("FILES: " + p)
        if a != b:
            res["ok"] = False
            only_a = sorted(set(a) - set(b)); only_b = sorted(set(b) - set(a)); diff = sorted(k for k in set(a) & set(b) if a[k] != b[k])
            res["notes"].append("FILES DIFFER only-python=%s only-candidate=%s changed=%s" % (only_a[:5], only_b[:5], diff[:5]))
            for k in diff[:2]: res["notes"].append("   %s\n   want %s\n   got  %s" % (k, json.dumps(a[k], ensure_ascii=False)[:300], json.dumps(b[k], ensure_ascii=False)[:300]))
        return res
    finally:
        if not keep: shutil.rmtree(root, ignore_errors=True)


def protocol_checks(cmd, tools):
    out = []
    def chk(name, ok, why=""): out.append({"name": "protocol/" + name, "klass": "PROTO", "ok": bool(ok), "notes": [] if ok else [why]})
    root = tempfile.mkdtemp(prefix="wb-oracle-proto-"); home = make_home(root, "on-std")
    env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HERMES_HOME": home, "TZ": "UTC", "HOME": home, "LANG": "C.UTF-8"}
    try:
        for ver in PROTO + ("1999-01-01",):
            s = Server(cmd, env); r = s.request("initialize", {"protocolVersion": ver, "capabilities": {}, "clientInfo": {"name": "o", "version": "1"}}); s.close()
            res = (r or {}).get("result") or {}
            want = ver if ver in PROTO else "2025-06-18"
            chk("initialize-version-" + ver, res.get("protocolVersion") == want, "got %r want %r" % (res.get("protocolVersion"), want))
        s = Server(cmd, env); r = s.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "o", "version": "1"}}); res = (r or {}).get("result") or {}
        chk("initialize-capabilities-tools", isinstance(res.get("capabilities"), dict) and "tools" in res["capabilities"], json.dumps(res)[:200])
        chk("initialize-serverinfo", isinstance(res.get("serverInfo"), dict) and res["serverInfo"].get("name") == "whiteboard-rs" and isinstance(res["serverInfo"].get("version"), str), json.dumps(res.get("serverInfo")))
        s.notify("notifications/initialized"); s.notify("notifications/unknown-thing", {"a": 1})
        r = s.request("ping"); chk("ping-after-notifications", r is not None and r.get("result") == {}, json.dumps(r))
        r = s.request("tools/list"); tl = ((r or {}).get("result") or {}).get("tools")
        want = [{"name": sc["name"], "description": sc["description"], "inputSchema": sc["parameters"]} for sc in (tools.LIST_SCHEMA, tools.READ_SCHEMA, tools.PROPOSE_SCHEMA, tools.CREATE_SCHEMA)]
        chk("tools-list-count", isinstance(tl, list) and len(tl) == 4, json.dumps(r)[:200])
        if isinstance(tl, list):
            by = {t.get("name"): t for t in tl if isinstance(t, dict)}
            for w in want:
                t = by.get(w["name"]) or {}
                chk("tools-list-" + w["name"] + "-description", t.get("description") == w["description"], "description differs")
                chk("tools-list-" + w["name"] + "-schema", t.get("inputSchema") == w["inputSchema"], "inputSchema differs")
        r = s.request("no/such/method"); chk("unknown-method-32601", (r or {}).get("error", {}).get("code") == -32601, json.dumps(r))
        r = s.request("tools/call", {"name": "nope_tool", "arguments": {}}); chk("unknown-tool-32602", (r or {}).get("error", {}).get("code") == -32602, json.dumps(r))
        r = s.request("tools/call", {"name": "whiteboard_list"}); tx = (((r or {}).get("result") or {}).get("content") or [{}])[0].get("text")
        chk("call-without-arguments-key", isinstance(tx, str) and json.loads(tx).get("ok") is True, json.dumps(r)[:200])
        r = s.request("tools/call", {"name": "whiteboard_list", "arguments": None}); tx = (((r or {}).get("result") or {}).get("content") or [{}])[0].get("text")
        chk("call-with-null-arguments", isinstance(tx, str), json.dumps(r)[:200])
        s.send_raw("this is not json"); s.send_raw(""); s.send_raw('{"jsonrpc":"2.0"}'); s.send_raw("[1,2,3]"); s.send_raw('{"id": 7}')
        r = s.request("ping"); chk("survives-garbage-lines", r is not None and r.get("result") == {}, json.dumps(r))
        big = "x" * 900_000
        r = s.request("tools/call", {"name": "whiteboard_read", "arguments": {"board": big}}, timeout=20); chk("large-argument", r is not None, "no reply to a 900 kB argument")
        code, err = s.close(); chk("exit-0-at-end-of-input", code == 0, "exit %r" % (code,)); chk("no-panic-in-stderr", "panicked" not in err, err[-200:])
        s = Server(cmd, env); s.request("initialize", {"protocolVersion": "2025-06-18"}); s.send_raw('{"jsonrpc":"2.0","id":99,"method":"ping"}\n{"jsonrpc":"2.0","id":100,"method":"ping"}')
        ids = []; t0 = time.time()
        while time.time() - t0 < 3 and len(ids) < 2:
            try: ids.append(json.loads(s.q.get(timeout=0.5)).get("id"))
            except (queue.Empty, ValueError): pass
        s.close(); chk("two-requests-in-one-write", sorted(ids) == [99, 100], "got ids %r" % (ids,))
        t = time.time(); s = Server(cmd, env); s.request("ping"); code, _ = s.close(wait=3); chk("exit-fast-without-handshake", code == 0 and time.time() - t < 3, "exit %r" % (code,))
    finally:
        shutil.rmtree(root, ignore_errors=True)
    return out


def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--server", required=True); ap.add_argument("--ref", default=os.path.join(HERE, "..", "ref"))
    ap.add_argument("--out"); ap.add_argument("--only", default=""); ap.add_argument("--keep", action="store_true")
    ap.add_argument("--allow-iserror-on-ok-false", action="store_true", help="host flags ok:false results as isError: compare content and files anyway"); a = ap.parse_args()
    global ALLOW_FLAG; ALLOW_FLAG = a.allow_iserror_on_ok_false
    cmd = shlex.split(a.server); store, tools = load_ref(os.path.abspath(a.ref))
    results = []
    for c in cases():
        if a.only and a.only not in c["name"]: continue
        results.append(run_case(c, store, tools, cmd, a.keep))
    if not a.only or "protocol" in a.only: results += protocol_checks(cmd, tools)
    hard = [r for r in results if not r.get("skipped")]
    fails = [r for r in hard if not r["ok"]]
    for r in results:
        if r.get("skipped"): print("SKIP %-45s %s" % (r["name"], r["notes"][0]))
    for r in fails:
        print("FAIL [%s] %s" % (r["klass"], r["name"]))
        for n in r["notes"]: print("   " + n)
    by = {}
    for r in hard: by.setdefault(r["klass"], [0, 0]); by[r["klass"]][0] += r["ok"]; by[r["klass"]][1] += 1
    soft = [r for r in hard if r.get("soft")]
    print("\nRESULT " + "  ".join("%s %d/%d" % (k, v[0], v[1]) for k, v in sorted(by.items())) + "  soft-notes %d  skipped %d" % (len(soft), len(results) - len(hard)) + ("  flagged-ok-false %d" % sum(1 for r in hard if r.get("flagged")) if ALLOW_FLAG else ""))
    for r in soft[:12]: print("  soft: %s: %s" % (r["name"], "; ".join(r["soft"])))
    if a.out: json.dump({"results": results, "summary": {k: v for k, v in by.items()}}, open(a.out, "w"), indent=1, default=str)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
