#!/usr/bin/env python3
"""Tier 2 for the stock Hermes cells: one real `hermes chat` turn against the scripted mock model (mock_model.py), in a throwaway HERMES_HOME.
  ab: the Python plugin `whiteboard` (tools in toolset `whiteboard`)
  ad: the Rust package `whiteboard-rs` (tools `mcp__whiteboard_rs__*` in toolset `mcp-whiteboard-rs`)
No credential is used (the api key in the config is the text `mock-key`). This script does not isolate the network: the run is loopback-only by the provider URL, not by a sandbox. Run it in a sealed container if you need that.
Usage: tier2_hermes.py ab|ad OUTDIR --src DIR --fixture DIR        Output: OUTDIR/{home,rec,hermes.stdout,hermes.stderr,run.json}"""
import argparse, json, os, shutil, signal, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
MOCK = HERE.parent / "chat" / "mock_model.py"   # the scripted fake model
if not MOCK.is_file():
    sys.exit("tier2_hermes: the fake model is missing: %s" % MOCK)
PROMPT = "Use the whiteboard tools: list the boards, read board plan1, send one proposal to plan1, then create a board named Retro. Then say you are done."
CELLS = {"ab": {"toolset": "whiteboard", "name": "whiteboard"},
         "ad": {"toolset": "mcp-whiteboard-rs", "name": "whiteboard-rs"}}

def reap(home):
    """End every process (this user) that carries HERMES_HOME=<home>. Stock Hermes starts a gateway process for each chat, and it outlives the command."""
    want = ("HERMES_HOME=%s" % home).encode()
    for _ in range(3):
        pids = []
        for name in os.listdir("/proc"):
            if not name.isdigit() or int(name) == os.getpid():
                continue
            try:
                with open("/proc/%s/environ" % name, "rb") as fh:
                    if want in fh.read().split(b"\0"):
                        pids.append(int(name))
            except OSError:
                continue
        if not pids:
            return 0
        for pid in pids:
            try:
                os.kill(pid, signal.SIGTERM)
            except OSError:
                pass
        time.sleep(2)
        for pid in pids:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
    return len(pids)


ap = argparse.ArgumentParser(); ap.add_argument("mode", choices=list(CELLS)); ap.add_argument("outdir")
ap.add_argument("--fixture", required=True, help="a folder with plugin-data/ (a fixture profile)"); ap.add_argument("--src", required=True, help="the plugin folder (ab) or the package folder (ad)"); ap.add_argument("--timeout", type=int, default=240)
a = ap.parse_args()
cell = dict(CELLS[a.mode], src=Path(a.src)); out = Path(a.outdir).resolve()
if out.exists():
    reap(out / "home")
    shutil.rmtree(out)
home, rec = out / "home", out / "rec"
(home / "plugins").mkdir(parents=True); rec.mkdir(parents=True)
shutil.copytree(cell["src"], home / "plugins" / cell["name"], ignore=shutil.ignore_patterns("__pycache__", ".git"))
shutil.copytree(Path(a.fixture) / "plugin-data", home / "plugin-data")

port_file = out / "port"
mock = subprocess.Popen([sys.executable, "-B", str(MOCK), "--port-file", str(port_file), "--record-dir", str(rec)], stderr=open(out / "mock.stderr", "w"))
try:
    for _ in range(100):
        if port_file.exists() and port_file.read_text().strip():
            break
        time.sleep(0.1)
    port = int(port_file.read_text().strip())
    (home / "config.yaml").write_text(
        "model:\n  provider: custom\n  base_url: http://127.0.0.1:%d/v1\n  default: mock-model\n  api_key: mock-key\nplugins:\n  enabled:\n    - %s\n" % (port, cell["name"]))
    env = {"PATH": os.environ["PATH"], "HOME": str(home), "HERMES_HOME": str(home), "TZ": "UTC", "LANG": "C.UTF-8", "NO_COLOR": "1"}
    t0 = time.time()
    cmd = ["hermes", "chat", "-Q", "-q", PROMPT, "-t", cell["toolset"], "--max-turns", "8", "--provider", "custom", "-m", "mock-model"]
    p = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=a.timeout, cwd=str(home))
    dur = time.time() - t0
    (out / "hermes.stdout").write_text(p.stdout); (out / "hermes.stderr").write_text(p.stderr)
    info = {"mode": a.mode, "exit": p.returncode, "seconds": round(dur, 1), "cmd": cmd, "port": port}
except subprocess.TimeoutExpired:
    info = {"mode": a.mode, "exit": "timeout", "seconds": a.timeout}
finally:
    info_reaped = reap(home)
    mock.terminate()
    try:
        mock.wait(timeout=5)
    except subprocess.TimeoutExpired:
        mock.kill()
info["processes_left_after_reap"] = info_reaped
(out / "run.json").write_text(json.dumps(info, indent=1))
print(json.dumps(info))
