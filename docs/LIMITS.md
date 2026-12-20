# Limits: what is not proven

Please read this page before you rely on the results.

## About the setup

- **One version of each host.** Hermes Agent v1.0.7 (2026.9.24) and Mercury at commit `1ab0ffd1`. Other versions may behave differently, and both projects move fast.
- **One Rust compiler.** The crate was built and tested only with Rust 1.100.1. The `msrv` in `clippy.toml` (1.85, Mercury's) is a lint setting, not a tested minimum.
- **Linux only, debug builds** of Mercury. Nothing was run on Windows or macOS. The server reads the clock and ids through `chrono` and `uuid`, which are portable, but no run proves it.
- **No real model.** Level 3 uses a scripted fake model. It proves that the host's own agent loop offers the tools, runs them, and returns the results. It does not show that a real model uses the tools well, or that it understands the tool descriptions.
- **Stock Hermes runs were not network-sealed.** They ran on loopback, with no credential, on a host where we could not isolate the network. A fresh Hermes data folder also installs its own Python runtime on first use (a pip step), and that step may use the network.
- **The Python reference is a snapshot.** The oracle compares with `verify/ref/` as it is in this repository. If the Python plugin changes, the oracle must be re-based.

## About Mercury

- **The user-facing install flow for a package outside the catalogue is not proven.** Mercury's gateway installs only from a catalogue source with a pinned commit and refuses a custom source. The lab had no network. So the Mercury cells call Mercury's own install function on a local folder. That proves Mercury's loader, its environment rules, the process start, the MCP handshake and the tool calls. It does not prove the install flow that a user would follow.
- **The gateway and the desktop were not driven.** The chat turn runs Mercury's engine (`Session::turn`) directly, in a test module. The gateway adds admission checks, profile handling and a client protocol that were not exercised.
- **The Mercury test modules are lab tools.** They are test code inside Mercury's engine crate, applied as a patch to a private copy. They are not offered as a change to Mercury.

## About the plugin

- **The session id.** An MCP call carries no session id. Three chat-link features of the Python plugin are therefore not available through the server (see [HOW-IT-WORKS.md](HOW-IT-WORKS.md)).
- **Inputs outside the 192 cases.** The oracle is broad but finite. A different input can behave differently.
- **Daylight-saving edges, and other zones.** Time-zone behaviour is checked in two zones plus the default.
- **Speed.** Not measured.
- **The desktop Whiteboard page.** The page that reads the inbox was not run. The inbox files are checked against what the Python plugin writes.
- **Shipping a binary.** A git install carries no binary. See [QUESTIONS.md](QUESTIONS.md).

## About the evidence

- **The author did not review the Rust line by line.** The crate was written by a coding model from a written brief and judged by tests it never saw. The tests are strong, but they are tests.
- **Tests for the tests.** The oracle, the bridges and the assessor each have controls that fail as they should. These controls are ad hoc scripts that are not all in this repository.
