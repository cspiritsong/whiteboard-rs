# verify/: the test rig

Everything that was used to check `whiteboard-rs` against the Python original, on stock Hermes and on Mercury. Start with [docs/TESTING.md](../docs/TESTING.md); this page is the map.

| Folder | What | Needs |
|---|---|---|
| `ref/` | the Python original, two files and its licence (unmodified copies) | nothing |
| `oracle/` | `oracle.py` (192 differential cases), `fake_server.py` (a reference server that calls the real Python tools), `mutants.sh` (14 deliberate faults) | python3 |
| `fixture/` | a small fixture profile with one board, `plan1` | nothing |
| `hermes/` | `hermes_bridge.py` (level 2 through stock Hermes), `tier2_hermes.py` (a real `hermes chat` turn) | a stock Hermes checkout |
| `chat/` | `mock_model.py` (the scripted fake model) and `assess_tier2.py` (the checker for a chat turn) | python3 |
| `mercury/` | a patch with two test modules for Mercury's engine crate, and a wrapper | a Mercury checkout |
| `results/` | the raw output of the runs behind the tables | nothing |

Two scripts for the common case:

```sh
verify/run-oracle.sh target/release/whiteboard-rs   # the server alone, 192 cases
verify/run-mutants.sh /tmp/mutants-out              # proof that the oracle can fail
```

Python 3, standard library only (run with 3.12 and 3.14). The scripts create temporary folders under the system temporary folder and remove them.

Paths: no script has a fixed path of its own. The bridges take the Hermes checkout as `--hermes-src` (or `HERMES_SRC`).
