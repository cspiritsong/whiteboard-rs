#!/usr/bin/env python3
"""Tier 1 bridge: an MCP stdio server whose tools/call goes through STOCK HERMES' own plugin discovery and tool registry. The oracle talks to this bridge
as if it were the plugin server; the plugin code and the Hermes code between them are the real ones.
  --mode ab : the Python plugin `whiteboard` (a directory with __init__.py) is installed in a throwaway HERMES_HOME, enabled in config.yaml, loaded by
              hermes_cli.plugins.discover_plugins, and called with tools.registry.registry.dispatch(<tool>, args).
  --mode ad : the Rust package (a directory with plugin.json, mcp.json, bin/whiteboard-rs) is installed the same way; tools.mcp.manager.discover_mcp_tools starts its
              server through Hermes' own stdio client, and the call is registry.dispatch("mcp__whiteboard_rs__<tool>", args). Hermes wraps the text as {"result": text}.
Conventions of the bridge (stock Hermes has no isError flag in-process): a dispatch result that is JSON with an "error" key and no "ok" key is reported as isError true
(this is how Hermes returns an exception or a refused argument). Everything else is a normal text result. No session id is passed, as in the oracle's cases.
Usage: hermes_bridge.py --mode ab|ad --src <plugin-or-package-dir> --hermes-src <path of a stock hermes-agent checkout>   (or the environment variable HERMES_SRC)"""
import argparse, json, os, shutil, sys

ap = argparse.ArgumentParser()
ap.add_argument("--mode", required=True, choices=["ab", "ad"])
ap.add_argument("--src", required=True)
ap.add_argument("--hermes-src", default=os.environ.get("HERMES_SRC"), help="path of a stock hermes-agent checkout (default: $HERMES_SRC)")
args = ap.parse_args()
if not args.hermes_src:
    sys.exit("hermes_bridge: give --hermes-src or set HERMES_SRC")

# Keep the protocol channel clean: everything that Hermes prints goes to stderr.
REAL_OUT = os.fdopen(os.dup(1), "w", buffering=1)
os.dup2(2, 1)
sys.stdout = sys.stderr

home = os.environ["HERMES_HOME"]
name = os.path.basename(os.path.normpath(args.src))
dest = os.path.join(home, "plugins", name)
os.makedirs(os.path.dirname(dest), exist_ok=True)
if not os.path.exists(dest):
    shutil.copytree(args.src, dest, ignore=shutil.ignore_patterns("__pycache__", ".git"))
cfg = os.path.join(home, "config.yaml")
if not os.path.exists(cfg):
    with open(cfg, "w") as fh:
        fh.write("plugins:\n  enabled:\n    - %s\n" % name)
sys.path.insert(0, args.hermes_src)

from hermes_cli.plugins import discover_plugins  # noqa: E402
discover_plugins()
if args.mode == "ad":
    from tools.mcp.manager import discover_mcp_tools  # noqa: E402
    discover_mcp_tools()
from tools.registry import registry  # noqa: E402

PREFIX = "mcp__whiteboard_rs__" if args.mode == "ad" else ""
TOOLS = ["whiteboard_list", "whiteboard_read", "whiteboard_propose", "whiteboard_create"]
LOADED = sorted(n for n in registry.get_all_tool_names() if n.endswith(tuple(TOOLS)))


def reply(rid, result=None, error=None):
    msg = {"jsonrpc": "2.0", "id": rid}
    msg.update({"error": error} if error else {"result": result})
    REAL_OUT.write(json.dumps(msg, ensure_ascii=False) + "\n")
    REAL_OUT.flush()


def classify(text):
    """(text, is_error) after the bridge conventions."""
    try:
        v = json.loads(text)
    except ValueError:
        return text, False
    if args.mode == "ad" and isinstance(v, dict):
        if set(v) == {"result"} and isinstance(v["result"], str):
            return v["result"], False
        if "error" in v and "ok" not in v:
            return json.dumps(v, ensure_ascii=False), True
    if args.mode == "ab" and isinstance(v, dict) and "error" in v and "ok" not in v:
        return text, True
    return text, False


def call(params):
    tool = params.get("name")
    if tool not in TOOLS:
        return None, {"code": -32602, "message": "unknown tool: %s" % tool}
    arguments = params.get("arguments") or {}
    if not isinstance(arguments, dict):
        return {"content": [{"type": "text", "text": "arguments must be an object"}], "isError": True}, None
    out = registry.dispatch(PREFIX + tool, arguments)
    if not isinstance(out, str):
        out = json.dumps(out, ensure_ascii=False)
    text, is_error = classify(out)
    return {"content": [{"type": "text", "text": text}], "isError": is_error}, None


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        if not isinstance(req, dict) or req.get("id") is None:
            continue
        rid, method, params = req["id"], req.get("method"), req.get("params") or {}
        if method == "initialize":
            reply(rid, {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "hermes-bridge-" + args.mode, "version": "0"}})
        elif method == "ping":
            reply(rid, {})
        elif method == "tools/list":
            reply(rid, {"tools": [{"name": t, "description": "bridge", "inputSchema": {"type": "object"}} for t in TOOLS if (PREFIX + t) in LOADED]})
        elif method == "tools/call":
            result, error = call(params)
            reply(rid, result, error)
        else:
            reply(rid, error={"code": -32601, "message": "method not found"})
    if args.mode == "ad":
        try:
            from tools.mcp.runtime import shutdown_mcp_servers
            shutdown_mcp_servers()
        except Exception as exc:  # noqa: BLE001
            print("shutdown:", exc, file=sys.stderr)
    sys.stderr.flush()
    os._exit(0)


if len(LOADED) != 4:
    print("bridge: expected 4 whiteboard tools in the Hermes registry, found %s" % LOADED, file=sys.stderr)
    os._exit(3)
main()
