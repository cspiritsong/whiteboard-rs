# Provenance: how this was made

## Who and what

The Rust crate was written with AI assistance, under the direction of the repository owner. Two kinds of model were used, in a fixed pattern:

- a **planning model** wrote a written brief for each round, from the facts that the owner had collected;
- a **coding model**, alone in a sealed box with no network, wrote the code from the brief. It could not ask questions. It never saw the oracle.

Every hand-in was scored by checks that the coding model did not know: a build with the full test suite, `rustfmt` and `clippy`, a scan for forbidden constructs (muted lints, `unsafe`, placeholders), the 192-case differential oracle, and a mutation run. The results, not a line-by-line human review, are the evidence.

## The rounds

| Round | What it did |
|---|---|
| 1 | The port: the four tools, the protocol loop, the package files, 35 tests. A later trace through stock Hermes found two problems: `updated` showed UTC and not the local zone, and ids came from `/dev/urandom`. The offline box could not resolve `chrono` and `uuid` without a lock file, so the coder had used fallbacks. |
| 2 | Repair: time zone through `chrono`, version 4 UUID ids, and a data-folder rule for a literal `${` (found by reading how Mercury handles `mcp.json`). |
| 3 | Environment: one optional entry in `mcp.json`, a README note, and a process test that starts the binary the way Mercury would. |
| 4 | Lint compliance: the strict lint table in `Cargo.toml` and `clippy.toml`, `sort_by_key` in one place, and `&Value` instead of `Value` in one function and in three test helpers. No behaviour change. Two attempts stopped before they made a commit (one on the test helpers, which were outside the brief; one on a wrong path in the instructions). The third passed. |

Final scored state: build and 45 tests pass; `rustfmt` and strict `clippy` are clean; no forbidden construct; the oracle passes 192 of 192; `cargo mutants` catches 188 of 188 viable mutants.

## What changed for this publication

The scored tree and this tree are the same, except for these edits, which change no behaviour:

| File | Change |
|---|---|
| `Cargo.toml` | the comment block above the lint tables was reworded. Every line of `[lints.rust]` and `[lints.clippy]` is unchanged. |
| `clippy.toml` | the comments were reworded. Every setting is unchanged. |
| `plugin.json`, `tests/package.rs` | the `author` name, and the expected text in the test that checks it |
| `README.md` | rewritten for readers outside the project |
| `verify/` | the lab scripts were cleaned: wording, and the paths of the author's machines replaced by arguments or environment variables. The logic of the oracle, the reference server, the fake model and the assessor is unchanged. |

## Verification of this tree

Run from a fresh copy of the repository (no build folder, no history), inside a container with no network and a read-only root, with Rust 1.100.1 and Python 3.12:

| Step | Result |
|---|---|
| `cargo build --locked --release` | succeeds |
| `cargo test --locked` | 45 tests pass, 0 fail |
| `cargo fmt --check` | clean |
| `cargo clippy --locked --all-targets -- -D warnings` | exit 0, no finding |
| `verify/run-oracle.sh` on the fresh binary | N 15/15, P 142/142, PROTO 26/26, R 9/9 (all 192 cases) |
| `verify/run-mutants.sh` | the clean server passes; each of the 14 faults fails at least one check |

Also run on the author's machine, against the published copies of the tools: the code of the oracle, the reference server, the fake model and the assessor equals the version that produced the results in `verify/results/` (docstrings ignored); the bridge for stock Hermes passes a case for both plugin kinds; a real `hermes chat` turn with the published runner and fixture passes 11 of 11 checks and equals the AB baseline.

These are the SHA-256 hashes of the source files. They are the same as in the scored tree.

| File | SHA-256 |
|---|---|
| `src/lib.rs` | `051cffe2b93ca186d037602ed31241c812a3f3747ba741a573d500205ebbf346` |
| `src/main.rs` | `cb00b981258843a98e022ae14a982b0b60179ca6e0818020b43d172cf1919317` |
| `src/propose.rs` | `0f944ddc56fb8122d8fb9efa6eb71a54b16656bc5015185e67af04889b2d0f75` |
| `src/pystr.rs` | `9e754068899bfd71618d9d7f48d286c32aa88ae2393dca58e6ea7de5d247d45c` |
| `src/rpc.rs` | `6b0ce0e8d4adc6fbb99b910324e38350578895c47305fe13ac9a6a8d4bb7bf70` |
| `src/schemas.rs` | `6a4bd1b38680eaf0a952a41209b37a66b65cd371c722520ecb5efc39ca590a50` |
| `src/store.rs` | `224f541710dea9c14b4a1e6464700fda50f34f6f4b6b297ba79608a30abb2ece` |
| `src/tools.rs` | `d38a35d0468abb9f497b1946edca2896823439e9a849c87237c41fb61e209ca2` |

## What is not in this repository

- The planning briefs and the model logs.
- The ad hoc scripts that checked the checkers (the bridges, the fake model and the assessor each had a short temporary script with controls). Their outcomes are described in [TESTING.md](TESTING.md).
- Anything from the hosts' own source other than the two test modules in `verify/mercury/`.

## Credit

The behaviour comes from the Whiteboard plugin by Adolanium (MIT). See [NOTICE.md](../NOTICE.md).
