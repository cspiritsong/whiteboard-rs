#!/usr/bin/env python3
"""A reference MCP server for whiteboard: it speaks the protocol of the oracle and answers each tool call by calling the
REAL Python tools (verify/ref/tools.py and store.py). It exists to prove the oracle: the oracle must pass 100% on it, and it must
fail on each deliberate mutant (env MUTANT=<name>). It is a test fixture, not a candidate server.
Usage: fake_server.py   (env HERMES_HOME, TZ, MUTANT optional; REF_DIR points at the folder with tools.py and store.py)"""
import importlib.util
import json
import os
import sys
import time
import types

REF = os.environ.get("REF_DIR", os.path.join(os.path.dirname(__file__), "..", "ref"))
MUTANT = os.environ.get("MUTANT", "")


def load():
    pkg = types.ModuleType("wbref")
    pkg.__path__ = [REF]
    sys.modules["wbref"] = pkg
    fol = types.ModuleType("wbref.follow")
    fol.root_chat = lambda s: s if isinstance(s, str) and s else ""
    sys.modules["wbref.follow"] = fol
    mods = {}
    for name in ("store", "tools"):
        spec = importlib.util.spec_from_file_location("wbref." + name, os.path.join(REF, name + ".py"))
        m = importlib.util.module_from_spec(spec)
        sys.modules["wbref." + name] = m
        spec.loader.exec_module(m)
        mods[name] = m
    return mods["store"], mods["tools"]


store, tools = load()
SPACE = "".join(chr(c) for c in range(0x110000) if chr(c).isspace())
RUST_WS = set(SPACE) - {chr(c) for c in range(0x1C, 0x20)}


def apply_mutant():
    m = MUTANT
    if not m:
        return
    clean_orig = tools._clean
    if m == "cut_bytes":
        tools._clean = lambda v, limit: " ".join(str(v or "").split()).encode("utf-8")[:limit].decode("utf-8", "ignore")
    elif m == "split_space_only":
        tools._clean = lambda v, limit: " ".join(str(v or "").split(" "))[:limit]
    elif m == "rust_whitespace":
        def clean(v, limit):
            s, out, cur = str(v or ""), [], ""
            for ch in s:
                if ch in RUST_WS:
                    if cur:
                        out.append(cur)
                    cur = ""
                else:
                    cur += ch
            if cur:
                out.append(cur)
            return " ".join(out)[:limit]
        tools._clean = clean
    elif m == "unstable_ties":
        orig = store.Boards.all
        def all_(self):
            out = list(reversed(orig(self)))
            out.sort(key=lambda b: -(b.get("updatedAt") or 0))
            return out
        store.Boards.all = all_
    elif m == "prefix_first":
        def find(self, ref):
            ref = str(ref or "").strip()
            if not ref:
                return None
            hit = self.get(ref) if store.BOARD_ID.match(ref) else None
            if hit:
                return hit
            low = ref.lower()
            boards = self.all()
            for b in boards:
                if str(b.get("name", "")).strip().lower() == low:
                    return b
            starts = [b for b in boards if str(b.get("name", "")).strip().lower().startswith(low)]
            return starts[0] if starts else None
        store.Boards.find = find
    elif m == "inbox_limit_51":
        store._MAX_INBOX = 51
    elif m == "status_allowed":
        tools._linked_here = lambda board, context: True
    elif m == "no_mkdir_boards":
        def init(self, root=None):
            self.dir = (root or store.data_dir()) / "boards"
            self.settings_path = self.dir.parent / "sharing.json"
        store.Boards.__init__ = init
    elif m == "summary_message":
        orig_err = tools._err
        tools._err = lambda message, **extra: orig_err(message.replace("Add a one-line summary", "Add a summary"), **extra)
    elif m == "title_cut_79":
        tools.MAX_TITLE = 79
    elif m == "gmtime":
        tools.time = types.SimpleNamespace(strftime=time.strftime, localtime=time.gmtime, time=time.time)
    elif m == "swallow_raise":
        pass  # handled in call()
    elif m == "iserror_on_ok_false":
        pass  # handled in call()
    elif m == "group_ids_25":
        pass  # handled below in call()
    elif m == "crash_on_odd":
        pass  # handled below in call()
    else:
        raise SystemExit("unknown mutant " + m)


apply_mutant()
FUNCS = {"whiteboard_list": tools.whiteboard_list, "whiteboard_read": tools.whiteboard_read,
         "whiteboard_propose": tools.whiteboard_propose, "whiteboard_create": tools.whiteboard_create}
SCHEMAS = [tools.LIST_SCHEMA, tools.READ_SCHEMA, tools.PROPOSE_SCHEMA, tools.CREATE_SCHEMA]


def reply(rid, result=None, error=None):
    msg = {"jsonrpc": "2.0", "id": rid}
    msg.update({"error": error} if error else {"result": result})
    sys.stdout.write(json.dumps(msg, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def call(params):
    name, args = params.get("name"), params.get("arguments") or {}
    if name not in FUNCS:
        return None, {"code": -32602, "message": "unknown tool: %s" % name}
    if MUTANT == "crash_on_odd" and isinstance(args.get("board"), list):
        os._exit(101)
    try:
        out = FUNCS[name](args)
        if MUTANT == "iserror_on_ok_false" and json.loads(out).get("ok") is False:  # a host that flags application errors
            return {"content": [{"type": "text", "text": out}], "isError": True}, None
        return {"content": [{"type": "text", "text": out}]}, None
    except Exception as exc:  # the Python tools do not catch these
        if MUTANT == "swallow_raise":
            return {"content": [{"type": "text", "text": "{}"}]}, None
        return {"content": [{"type": "text", "text": "tool failed: %s" % type(exc).__name__}], "isError": True}, None


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        if not isinstance(req, dict):
            continue
        rid, method, params = req.get("id"), req.get("method"), req.get("params") or {}
        if rid is None:
            continue  # notification
        if method == "initialize":
            wanted = params.get("protocolVersion")
            version = wanted if wanted in ("2025-06-18", "2025-03-26", "2024-11-05") else "2025-06-18"
            reply(rid, {"protocolVersion": version, "capabilities": {"tools": {}},
                        "serverInfo": {"name": "whiteboard-rs", "version": "0.0.0-reference"}})
        elif method == "ping":
            reply(rid, {})
        elif method == "tools/list":
            reply(rid, {"tools": [{"name": s["name"], "description": s["description"], "inputSchema": s["parameters"]} for s in SCHEMAS]})
        elif method == "tools/call":
            result, error = call(params)
            reply(rid, result, error)
        else:
            reply(rid, error={"code": -32601, "message": "method not found: %s" % method})


if __name__ == "__main__":
    main()
