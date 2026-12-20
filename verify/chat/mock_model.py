#!/usr/bin/env python3
"""Mock OpenAI-compatible chat model for Tier 2 (loopback, standard library only).

It follows one fixed script and records every request, so the tool results that the HOST sent back are the evidence.
  request with no `tools` array (a helper call, for example a title)  -> a short text answer, recorded as kind "aux"
  direct mode (the four whiteboard tools are in the tools array):
    k tool messages so far (k = 0, 1, 2, 3)                            -> a call to whiteboard_list, _read, _propose, _create, in that order
    4 or more tool messages                                            -> a final text answer
  deferred mode (the host offers only tool_search, tool_describe and tool_call, as stock Hermes does):
    k = 0 tool_search("whiteboard"); k = 1 tool_describe(the four names that the search RESULT holds); k = 2..5 tool_call for list, read, propose, create; k >= 6 final text
A tool is found in the request's tools array by the end of its name (the host may add a prefix, such as `mcp__whiteboard_rs__`).
If a tool is not offered, the mock answers with the text `MOCK-MISSING <name>` and records it. Nothing else is guessed.
Both streaming (SSE) and plain replies are supported.
Usage: mock_model.py --port-file PATH --record-dir DIR [--port 0]
Files: <record-dir>/requests.jsonl (one summary line for each request), <record-dir>/req-NNN.json (the full request body)."""
import argparse, json, os, re, sys, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

STEPS = [
    ("whiteboard_list", {}),
    ("whiteboard_read", {"board": "plan1"}),
    ("whiteboard_propose", {"board": "plan1", "summary": "Tier 2 check", "notes": [{"text": "Mock note", "reason": "Tier 2 chat run"}]}),
    ("whiteboard_create", {"name": "Retro", "layout": "columns", "sections": [{"title": "Good"}, {"title": "Bad"}]}),
]
FINAL = "Done. I called list, read, propose and create."
LOCK = threading.Lock()
STATE = {"n": 0}
RECORD_DIR = "."


def tool_names(body):
    out = []
    for t in body.get("tools") or []:
        fn = t.get("function") if isinstance(t, dict) else None
        out.append((fn or t).get("name", "") if isinstance(t, dict) else "")
    return out


def found_names(msgs):
    """The full names of the four tools, as the host printed them in a tool result (not guessed)."""
    text = []
    for m in msgs:
        if m.get("role") in ("tool", "function"):
            c = m.get("content")
            text.append(c if isinstance(c, str) else json.dumps(c))
    seen = {}
    for full in re.findall(r"[A-Za-z0-9_.\-]*whiteboard_(?:list|read|propose|create)\b", "\n".join(text)):
        short = "whiteboard_" + full.rsplit("whiteboard_", 1)[1]
        if len(full) > len(seen.get(short, "")):
            seen[short] = full
    return seen


def decide(body):
    msgs = body.get("messages") or []
    tools = tool_names(body)
    n_tool = sum(1 for m in msgs if m.get("role") in ("tool", "function"))
    if not tools:
        return {"kind": "aux", "text": "mock title"}
    if n_tool >= len(STEPS) and not (not [t for t in tools if t.endswith(tuple(x[0] for x in STEPS))] and "tool_call" in tools):
        return {"kind": "final", "text": FINAL}
    names = [t for t in tools if t.endswith(tuple(x[0] for x in STEPS))]
    if not names and {"tool_search", "tool_describe", "tool_call"} <= set(tools):
        found = found_names(msgs)
        if n_tool >= 2 + len(STEPS):
            return {"kind": "final", "text": FINAL}
        if n_tool == 0:
            return {"kind": "call", "name": "tool_search", "args": {"queries": ["whiteboard"]}, "step": 0, "mode": "deferred"}
        if len(found) < len(STEPS):
            return {"kind": "missing", "text": "MOCK-MISSING tool names in the search result (found %s)" % sorted(found), "want": "names", "mode": "deferred"}
        if n_tool == 1:
            return {"kind": "call", "name": "tool_describe", "args": {"names": [found[x[0]] for x in STEPS]}, "step": 1, "mode": "deferred"}
        short, args = STEPS[n_tool - 2]
        return {"kind": "call", "name": "tool_call", "args": {"calls": [{"name": found[short], "arguments": args}]}, "step": n_tool, "mode": "deferred", "inner": found[short]}
    short, args = STEPS[n_tool]
    full = next((t for t in tools if t == short or t.endswith("__" + short) or t.endswith("." + short) or t.endswith(short)), None)
    if full is None:
        return {"kind": "missing", "text": "MOCK-MISSING " + short, "want": short}
    return {"kind": "call", "name": full, "args": args, "step": n_tool}


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, format, *args):  # noqa: A002  keep stderr quiet
        return None

    def _send(self, code, payload, ctype="application/json"):
        data = payload if isinstance(payload, bytes) else json.dumps(payload).encode()
        self.send_response(code); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)

    def do_GET(self):
        if self.path.rstrip("/").endswith("/models") or self.path.rstrip("/") in ("/v1", "/models"):
            self._send(200, {"object": "list", "data": [{"id": "mock-model", "object": "model", "created": 0, "owned_by": "mock", "context_length": 200000}]})
        else:
            self._send(404, {"error": "not found"})

    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length) if length else b""
        try:
            body = json.loads(raw or b"{}")
        except ValueError:
            self._send(400, {"error": "bad json"}); return
        if not self.path.rstrip("/").endswith("/chat/completions"):
            self._send(404, {"error": "unsupported path " + self.path}); return
        d = decide(body)
        with LOCK:
            STATE["n"] += 1; i = STATE["n"]
        msgs = body.get("messages") or []
        tools_msgs = [m for m in msgs if m.get("role") in ("tool", "function")]
        last_tool = tools_msgs[-1].get("content") if tools_msgs else None
        if isinstance(last_tool, list):
            last_tool = "".join(p.get("text", "") for p in last_tool if isinstance(p, dict))
        with open(os.path.join(RECORD_DIR, "req-%03d.json" % i), "w") as fh:
            json.dump(body, fh, indent=1)
        summary = {"i": i, "t": time.time(), "kind": d["kind"], "stream": bool(body.get("stream")), "n_messages": len(msgs), "n_tool_msgs": len(tools_msgs), "tools_offered": [n for n in tool_names(body) if "whiteboard" in n],
                   "n_tools_offered": len(body.get("tools") or []), "decision": {k: v for k, v in d.items() if k != "text"}, "last_tool_result": last_tool}
        with LOCK, open(os.path.join(RECORD_DIR, "requests.jsonl"), "a") as fh:
            fh.write(json.dumps(summary, ensure_ascii=False) + "\n")
        self.respond(body, d, i)

    def respond(self, body, d, i):
        cid, model = "chatcmpl-mock-%d" % i, body.get("model") or "mock-model"
        usage = {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}
        if d["kind"] == "call":
            tc = {"id": "call_%d" % i, "type": "function", "function": {"name": d["name"], "arguments": json.dumps(d["args"])}}
            msg, finish = {"role": "assistant", "content": None, "tool_calls": [tc]}, "tool_calls"
        else:
            msg, finish = {"role": "assistant", "content": d["text"]}, "stop"
        if not body.get("stream"):
            self._send(200, {"id": cid, "object": "chat.completion", "created": 0, "model": model, "choices": [{"index": 0, "message": msg, "finish_reason": finish}], "usage": usage}); return
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.send_header("Cache-Control", "no-cache"); self.send_header("Transfer-Encoding", "chunked"); self.end_headers()

        def chunk(delta, fin=None, extra=None):
            payload = {"id": cid, "object": "chat.completion.chunk", "created": 0, "model": model, "choices": [{"index": 0, "delta": delta, "finish_reason": fin}]}
            payload.update(extra or {})
            data = ("data: " + json.dumps(payload) + "\n\n").encode()
            self.wfile.write(("%x\r\n" % len(data)).encode() + data + b"\r\n"); self.wfile.flush()
        if d["kind"] == "call":
            chunk({"role": "assistant", "content": None, "tool_calls": [{"index": 0, "id": tc["id"], "type": "function", "function": {"name": d["name"], "arguments": ""}}]})
            chunk({"tool_calls": [{"index": 0, "function": {"arguments": json.dumps(d["args"])}}]})
        else:
            chunk({"role": "assistant", "content": ""}); chunk({"content": d["text"]})
        chunk({}, finish, {"usage": usage})
        data = b"data: [DONE]\n\n"
        self.wfile.write(("%x\r\n" % len(data)).encode() + data + b"\r\n0\r\n\r\n"); self.wfile.flush()


def main():
    global RECORD_DIR
    ap = argparse.ArgumentParser(); ap.add_argument("--port", type=int, default=0); ap.add_argument("--port-file", required=True); ap.add_argument("--record-dir", required=True)
    args = ap.parse_args(); RECORD_DIR = args.record_dir; os.makedirs(RECORD_DIR, exist_ok=True)
    srv = ThreadingHTTPServer(("127.0.0.1", args.port), H)
    with open(args.port_file, "w") as fh:
        fh.write(str(srv.server_address[1]))
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    sys.exit(main())
