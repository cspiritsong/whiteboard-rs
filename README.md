# whiteboard-rs

The four Hermes Whiteboard agent tools, as a plugin package (source only: you build the native Rust server yourself).

`whiteboard-rs` lets an AI agent list, read, propose changes to, and create Whiteboard boards. It is a Rust port of the MIT-licensed Whiteboard plugin for Hermes (credit: see [NOTICE.md](NOTICE.md)). It speaks MCP over stdio, and it ships as an Agent Plugins v1 package (`plugin.json` and `mcp.json`). Once the binary is built into `bin/`, the folder can be installed on a host that reads that format, without a Python runtime. A git install alone carries no binary (see *Build and install*).

This repository has two jobs.

1. **The package itself.** A small, strictly linted Rust crate that behaves like the Python original.
2. **A worked example and a test rig.** It shows how a Python plugin and a Rust plugin run on both stock Hermes and Mercury, and how to check that they behave the same. All the tests, bridges and results are in [`verify/`](verify/).

## The four combinations

Two hosts, two kinds of plugin, four combinations. We ran all four.

| | Python plugin | Rust plugin (this repo) |
|---|---|---|
| **Stock Hermes** | AB: the baseline | AD |
| **Mercury** | CB | CD |

Every cell was tested at three levels. Level 1: the host loads the plugin and lists four tools. Level 2: 166 tool calls, with results and files compared with the Python original. Level 3: a real agent turn, with a scripted fake model that calls the tools through the host's own agent loop.

| Cell | Level 2 (calls) | Level 3 (agent turn) | Verdict |
|---|---|---|---|
| AB | all 166 equal (the baseline) | 10 of 10 checks (the baseline) | works |
| AD | 164 of 166 equal | 11 of 11, equal to AB | works, one difference |
| CB | all 166 equal, **with one oracle option** | 11 of 11, equal to AB | works, with differences |
| CD | 164 of 166 equal | 11 of 11, equal to AB | works, one difference |

*(AB has 10 checks because it is the baseline; the other three cells add an 11th check verifying that their normalised tool results match AB.)*

The differences are small, and all are explained in [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md). In short:

- **Time zone (AD and CD, 2 cases).** Neither host passes `TZ` to a plugin server. The Python plugin runs inside the host and follows the host's `TZ`. The Rust server uses the system zone.
- **Error flag (CB).** Mercury's Python host sets `isError: true` on 72 of the 142 parity results. These are the ordinary refusals, which carry both `"ok": false` and an `"error"` key; Mercury's `crates/python-host/src/host.py` (line 559 at `1ab0ffd1`) checks for the `error` key. The text and the files still equal the original.
- **Approval (Mercury).** In its default (`smart`) mode, Mercury asked for approval before each of the four plugin tool calls in our headless test turn. Stock Hermes asked nothing.

What is **not** proven is listed in [docs/LIMITS.md](docs/LIMITS.md). Please read it before you rely on any of this.

## Build and install

Built and tested with Rust 1.100.1. The server has three dependencies (`serde_json`, `chrono`, `uuid`). The lint setting `msrv = "1.85"` in `clippy.toml` matches Mercury's workspace; an older compiler was not tested.

```sh
cargo build --locked --release
mkdir -p bin
cp target/release/whiteboard-rs bin/whiteboard-rs
```

Keep `plugin.json`, `mcp.json` and `bin/whiteboard-rs` together. That folder is the package. `mcp.json` starts `./bin/whiteboard-rs`, relative to the package folder.

A git install carries no binary (`bin/` is not committed). So the binary must be built and copied in, or shipped some other way. How a native binary should travel inside a plugin package is an open question for the host maintainers: see [docs/QUESTIONS.md](docs/QUESTIONS.md).

Where the server keeps its data, in this order: the non-empty `WHITEBOARD_DATA_DIR`; else `HERMES_HOME/plugin-data/whiteboard`; else `~/.hermes/plugin-data/whiteboard`. A value that still contains the text `${` (an unexpanded placeholder) counts as not set.

## Run the tests

```sh
cargo test --locked                                  # 45 tests
cargo clippy --locked --all-targets -- -D warnings   # strict lints, must print nothing
verify/run-oracle.sh target/release/whiteboard-rs    # 192 differential cases against the Python original
```

The oracle runs the real Python tools (`verify/ref/`) and your server on the same fixture folders, with the same arguments. It compares the results and the files that each call leaves behind. See [docs/TESTING.md](docs/TESTING.md).

## What is in the repository

| Path | What |
|---|---|
| `src/`, `tests/` | the Rust server and its tests |
| `plugin.json`, `mcp.json` | the Agent Plugins v1 package files |
| `docs/` | how it works, compatibility, testing, limits, open questions, provenance |
| `verify/ref/` | the Python original (unmodified copy of two files, MIT), used as the reference |
| `verify/oracle/` | the differential oracle, a reference server, and a mutation script that proves the oracle can fail |
| `verify/hermes/` | bridges that run the oracle and a chat turn through stock Hermes |
| `verify/chat/` | the scripted fake model and the checker for the chat turn |
| `verify/mercury/` | two test modules for Mercury's engine crate, as a patch, so that Mercury's own install and chat code can be driven |
| `verify/results/` | the raw results behind the tables above |

## Provenance

The crate was written with AI assistance: a planning model wrote the briefs and a coding model wrote the code, under the direction of the repository owner. The coding model never saw the oracle. The evidence is the test results, not a line-by-line human review. Details are in [docs/PROVENANCE.md](docs/PROVENANCE.md).

## Licence

MIT. The original copyright notice of the Python plugin is kept in [LICENSE](LICENSE).
