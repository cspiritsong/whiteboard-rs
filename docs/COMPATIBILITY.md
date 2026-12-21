# Compatibility: four combinations, three levels

Versions tested (one of each, Linux; Mercury built in debug mode, `whiteboard-rs` built with `--release`):

- **Stock Hermes:** Hermes Agent v1.0.7 (2026.9.24), stable.
- **Mercury:** the `main` branch at commit `1ab0ffd1` (workspace version 0.4.0).
- **This crate:** the commit that this repository holds, built with Rust 1.100.1. Build and tests are run with `--locked`.

Hosts differ in many small ways. This page lists what we saw. Everything marked *Observed* was seen in a run; the raw files are in [`verify/results/`](../verify/results/).

## The result

| Cell | Host | Plugin | Level 1: loads, lists 4 tools | Level 2: 166 calls (N, P, R) | Level 3: agent turn | Verdict |
|---|---|---|---|---|---|---|
| AB | stock Hermes | Python | yes | 15/15, 142/142, 9/9 | 10 of 10 checks | works (baseline) |
| AD | stock Hermes | Rust | yes | 15/15, **140/142**, 9/9 | 11 of 11, equal to AB | works, one difference |
| CB | Mercury | Python | yes | 15/15, 142/142 **with an oracle option**, 9/9 | 11 of 11, equal to AB | works, with differences |
| CD | Mercury | Rust | yes | 15/15, **140/142**, 9/9 | 11 of 11, equal to AB | works, one difference |

How to read level 2. The oracle has 192 cases in four classes. **P** (142): parity, the result and the files must equal the Python original's. **R** (9): the Python original raises, and the server must answer with an error result, leave the same files, and stay alive. **N** (15): no panic, the server must answer and stay alive. **PROTO** (26): protocol behaviour of a server that you start directly. A host adds its own protocol layer, so the 26 protocol checks are skipped for host cells, which leaves 166 cases.

Level 3 is judged by an assessor that reads what the host sent back to the model (see [TESTING.md](TESTING.md)). "Equal to AB" means the four tool results, after normalising, equal the baseline cell's.

## Differences

### 1. Time zone (AD and CD; 2 cases of 142)

Cases `list/tz-kuala-lumpur` and `list/tz-new-york` set `TZ` for the host process. *Observed:* neither host passes `TZ` to an MCP server, so the Rust server uses the system zone, and the `updated` text differs by the zone offset. The Python plugin runs inside the host process and follows that process's `TZ`.

When it matters: only if `TZ` is set for the host alone and differs from the system zone. We left it. The package declares no `TZ` entry. Another option is to declare `"TZ": "${TZ}"` in `mcp.json` and make the server ignore a value that still contains `${`. Stock Hermes would then forward `TZ` when it is set. Mercury would pass the literal text, which the server would ignore. We did not build it, because it changes the package for a case that is rare.

### 2. The error flag (CB)

*Observed:* Mercury's Python host sets `isError: true` on every tool result whose parsed JSON object contains an `"error"` key (`crates/python-host/src/host.py`, line 559 at `1ab0ffd1`). In this suite that is exactly the 72 of 142 parity results that carry both `"ok": false` and `"error"` (zero `ok: true` parity results contain `"error"`). The text and the files are equal to the original in all 142. Mercury does not add the flag to a result that comes from an MCP server (CD). The Python function itself has no such flag. `whiteboard-rs` returns `isError: false` for these ordinary refusals, as the Python function does.

The strict oracle run fails 72 cases for this one reason (`verify/results/tier1/CB-mercury-python-strict.txt`). The oracle option `--allow-iserror-on-ok-false` ignores the flag on an `ok: false` result and still compares text and files (`...-with-iserror-option.txt`). The option is keyed on `ok: false` because every flagged result in this suite carries both `"ok": false` and `"error"`; Mercury's own trigger is the `"error"` key. The option is off by default. It does not excuse a changed text, a changed file, a missing flag on a raised failure, or an error flag on an `ok: true` result. The oracle's own mutation test proves that.

### 3. How a tool reaches the model (level 3)

| | Stock Hermes | Mercury |
|---|---|---|
| Tool names the model sees | Python: `whiteboard_list`. MCP: `mcp__whiteboard_rs__whiteboard_list`. | Python: `mcp_whiteboard__whiteboard_list`. MCP: `mcp_whiteboard_rs__whiteboard_list`. |
| How tools are offered | On demand. The model gets `tool_search`, `tool_describe` and `tool_call` and finds plugin tools through them. | Directly, in the tool list of every request. |
| Result shape | Python: plain text. MCP: wrapped in an `<untrusted_tool_result source="...">` envelope that tells the model to treat the content as data; the body is `{"result": "<text>"}`. | The MCP content array, unchanged: `{"content":[{"type":"text","text":"..."}],"isError":false}`. |

Both are host design choices. The assessor removes each envelope before it compares results.

### 4. Approval (Mercury)

*Observed:* in Mercury's default (`smart`) mode, our headless test turn asked for approval before each of the four plugin tool calls, for the Rust package and the Python plugin alike. The test answered yes to each. Stock Hermes asked for nothing for these tools. *Inferred:* an unattended Mercury turn would wait or deny without an approval handler; that reflects Mercury's policy for outside tools, not a property of the plugin.

### 5. The Python plugin on Mercury needs a Python host

*Observed:* in a test build, installing the Python plugin fails with `This build has no Python runtime for upstream plugins`. Mercury looks for its Python host binary next to the running binary; the variable `MERCURY_PYTHON_HOST` overrides that (see the comment on `python_host()` in `crates/engine/src/plugins.rs`). With the variable set, the Python plugin installs and runs (CB: 11 of 11). This is how Mercury ships Python plugins, so it is a fact about test builds, not a finding against the plugin.

### 6. Environment handed to a plugin server

| | Stock Hermes | Mercury |
|---|---|---|
| Variables from the app | `PATH`, `HOME`, `USER`, `LANG`, `LC_ALL`, `TERM`, `SHELL`, `TMPDIR` | the same eight |
| `HERMES_HOME` | set by the host | set by the host |
| `TZ` | not passed | not passed |
| `${NAME}` in `mcp.json` `env` | expanded; an unset name is dropped | **not expanded**; the literal text is passed, and the entry's own value wins over the host's |

This is why the package declares only one optional variable, and why the server treats a value that holds `${` as not set. A test (`tests/proc_mercury_env.rs`) starts the binary the way Mercury would and checks that nothing is created in the working folder.

## What each cell used

- **AB:** the oracle through a bridge that uses stock Hermes' own plugin loader and tool registry (`verify/hermes/hermes_bridge.py`); a real `hermes chat` turn (`verify/hermes/tier2_hermes.py`).
- **AD:** the same, with the package. Stock Hermes' own MCP discovery starts the Rust server through its own stdio client.
- **CB:** the oracle through Mercury's own Python host binary (`mercury-python-host serve <plugin>`); a real engine turn (`Session::turn`) in a test module.
- **CD:** the oracle through a test module in Mercury's engine crate that calls Mercury's own `install_checkout_with_enabled`, `connect_all` and MCP client; a real engine turn in a second test module. These two modules are in `verify/mercury/` as a patch for the commit above. They are lab tools, not proposals for Mercury's core.
