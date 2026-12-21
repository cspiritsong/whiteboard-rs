# How it was tested

Three ideas drive the testing.

1. **Compare with the original, not with a spec.** The Python plugin is the reference. An oracle that the author of the Rust code (a coding model) never saw runs the real Python tools and the candidate server on identical fixture folders, with identical arguments, and compares what comes back and what is left on disk.
2. **Go through the host's own code.** Each host cell is tested through that host's own plugin loader, MCP client or Python host, not through a copy of them.
3. **Every check must be able to fail.** For each check we also ran a control that must fail (a stub that does nothing, a server with one deliberate fault), and a control that must pass.

## The oracle (`verify/oracle/oracle.py`)

The oracle starts the server command that you give it, once per case, in a fresh temporary folder that holds a fixture profile. The server gets a clean environment (`PATH`, `HERMES_HOME`, `TZ`, `HOME`, `LANG`). The oracle calls the Python reference with the same arguments in a copy of the same folder, then compares:

- the parsed JSON result;
- the folder tree and the JSON files that the call leaves behind;
- (for a server that you start directly) the protocol behaviour.

There are 192 cases in four classes:

| Class | Cases | Rule |
|---|---|---|
| **P** parity | 142 | Result and files must equal the Python original's. |
| **R** raise | 9 | Python raises. The server must answer with an error result, leave the same files, and stay alive. |
| **N** no panic | 15 | The server must answer, stay alive, and exit 0 at the end of input. |
| **PROTO** | 26 | Handshake, versions, unknown methods, malformed input, notifications. |

Cases cover list, read, propose and create with many inputs: limits and off-by-one lengths, Unicode, white-space rules, wrong types, board files with broken fields, sorted order with ties, time zones, and the data-folder rules.

Host cells use `--only /`, which selects the 166 cases whose names contain a slash and skips the 26 protocol checks (a host adds its own protocol layer, and the bridges identify themselves).

The option `--allow-iserror-on-ok-false` is off by default. It makes the oracle ignore an `isError` flag on a result whose text holds `"ok": false`, and still compare text and files. It exists because of Mercury's Python host, which triggers `isError` on an `"error"` key (`crates/python-host/src/host.py:559` at `1ab0ffd1`) — in this suite every flagged parity result carries both `"ok": false` and `"error"` (see [COMPATIBILITY.md](COMPATIBILITY.md)).

### Proving the oracle can fail

`verify/oracle/fake_server.py` is a reference server that calls the real Python tools. The oracle must pass 192 of 192 on it. `verify/oracle/mutants.sh` then runs the oracle against 14 deliberate faults of that server (for example text cut by bytes instead of characters, Rust white-space rules, unstable ordering of ties, a limit of 51 instead of 50, a swallowed raise). Each fault must fail at least one check. Result: the clean server passes, and each of the 14 faults is caught.

### Proving the Rust code is held to the same standard

`cargo mutants` (188 viable mutants) found no mutant that the crate's own tests let through; 6 mutants were unviable (they did not compile). This run uses the crate's tests only. The oracle is a separate check. The crate carries a strict lint table (see `Cargo.toml` and `clippy.toml`), and `cargo clippy --locked --all-targets -- -D warnings` prints nothing.

## Level 2 through each host

| Cell | Server command given to the oracle |
|---|---|
| AB, AD | `verify/hermes/hermes_bridge.py`: an MCP stdio server whose calls go through stock Hermes' own plugin discovery and tool registry (AB), or through Hermes' own MCP discovery and stdio client (AD) |
| CB | Mercury's own Python host: `mercury-python-host serve <plugin folder>` |
| CD | a test module inside Mercury's engine crate (`verify/mercury/`), which calls Mercury's own install, connect and MCP client code, wrapped by `verify/mercury/cd-server.sh` |

Each bridge was checked against controls. The stock Hermes bridge and the Mercury bridges each failed on a stub package that does nothing. A plugin or server with one deliberate fault (a title limit of 79 instead of 80, or a changed field) was caught through the bridges that we tried it on. The Mercury chat bridge also passed a clean reference server. See `verify/results/` for the files.

## Level 3: one real agent turn

A scripted fake model (`verify/chat/mock_model.py`, standard library only) listens on loopback and speaks the OpenAI chat protocol, with streaming. The host runs a real agent turn against it. The model follows one script: list, read, propose, create, then a final answer. If the host offers the tools directly, the model calls them. If the host offers only `tool_search`, `tool_describe` and `tool_call`, the model searches, describes, then calls, and it reads the tool names from the search result. The model records every request it gets, so the tool results that the *host* sent back are the evidence.

`verify/chat/assess_tier2.py` checks the record:

| Check | What |
|---|---|
| S1 | the script ran to its end, the final answer was given, nothing was missing |
| S2 | four results came back, in the order list, read, propose, create |
| S3 | each result is `ok: true` and carries its expected facts |
| S4 | exactly two inbox files exist, and no folder with `${` in its name |
| S5 | the four normalised results equal the baseline cell's (with `--baseline`) |

Normalising removes each host's own envelope (see [COMPATIBILITY.md](COMPATIBILITY.md)) and the `updated` text (a time-zone matter, checked by level 2).

Controls: a stub package fails S1 to S4. A reference server with one fault passes S1 to S4 and fails S5 (`list` and `read` differ). The same reference server without the fault passes everything. The assessor itself has controls for each check.

## Sealed runs

The Rust server, the Mercury cells and the chat turns for Mercury were run in a container with no network, a read-only root, a small temporary file system, and no capabilities, for example:

```sh
podman run --rm --network none --read-only --tmpfs /tmp:rw,size=1g --cap-drop=all \
  --security-opt no-new-privileges -v <binary>:/gw/server:ro -v <fixtures>:/fix:ro ...
```

The stock Hermes runs were **not** sealed: that host has no network isolation available to us. They ran against loopback, with no credential (the key in the config is the text `mock-key`).

## Reproducing each cell

Paths in angle brackets are yours. Fixture data is in `verify/fixture/`.

```sh
# the Rust server alone: all 192 cases
verify/run-oracle.sh target/release/whiteboard-rs
# proof that the oracle can fail
verify/run-mutants.sh /tmp/mutants-out

# AB or AD, level 2 (needs a stock Hermes checkout)
python3 verify/oracle/oracle.py --ref verify/ref --only / \
  --server "python3 verify/hermes/hermes_bridge.py --mode ad --src <package folder> --hermes-src <hermes checkout>"
#   use --mode ab --src <python plugin folder> for AB

# AB or AD, level 3 (a real `hermes chat` turn; creates a throwaway HERMES_HOME)
python3 verify/hermes/tier2_hermes.py ad <outdir> --src <package folder> --fixture verify/fixture
python3 verify/chat/assess_tier2.py ad <outdir> --data-dir <outdir>/home/plugin-data/whiteboard \
  --exit-code 0 --final-text <outdir>/hermes.stdout

# CB, level 2 (needs a Mercury build)
python3 verify/oracle/oracle.py --ref verify/ref --only / --allow-iserror-on-ok-false \
  --server "<mercury-python-host> serve <python plugin folder>"

# CD, level 2 and CB and CD, level 3: see verify/mercury/README.md
```

`verify/results/` holds the raw output of each run that the tables are based on.
