# verify/mercury: driving Mercury's own code

Mercury's install and chat functions are private to its engine crate, and its gateway refuses a custom plugin source. To test with Mercury's own code, we added two test modules to the engine crate in a private copy. They are lab tools. They are not offered as a change to Mercury.

Pinned to: Mercury `main` at commit `1ab0ffd1` (workspace version 0.4.0).

| File | What |
|---|---|
| `mercury-lab.patch` | the whole change: two lines in `crates/engine/src/plugins.rs` and the two new files below |
| `s5_cd.rs` | a test that installs a package with Mercury's `install_checkout_with_enabled`, connects with `connect_all`, and then acts as an MCP server on stdio. It relays each `tools/call` to Mercury's own MCP client. (The name: stage 5 of our test plan, cell **CD**.) |
| `s5_t2.rs` | a test that installs a package the same way and then runs one real engine turn, `Session::turn`, against an OpenAI-compatible endpoint that you name |
| `cd-server.sh` | a wrapper that runs the first test and keeps only its JSON-RPC lines |

Both tests do nothing, and pass, unless their environment variables are set. So a normal `cargo test` is not disturbed.

## Apply and build

```sh
git clone <mercury repository> mercury && cd mercury && git checkout 1ab0ffd1
git apply <this repository>/verify/mercury/mercury-lab.patch
cargo test --locked -p mercury-engine --lib --no-run     # prints the path of the test binary
```

## Level 2 through Mercury's install, connect and MCP code (cell CD)

```sh
python3 verify/oracle/oracle.py --ref verify/ref --only / \
  --server "bash verify/mercury/cd-server.sh <test binary> <package folder named whiteboard-rs>"
```

The oracle sets `HERMES_HOME` for each case. The folder name of the package is the plugin name.

## Level 2 through Mercury's Python host (cell CB)

No patch needed. Build `mercury-python-host` and give the oracle:

```sh
--server "<mercury-python-host> serve <python plugin folder>"   --allow-iserror-on-ok-false
```

Without the option, 72 cases fail for one reason: the flag that Mercury's Python host sets (see [docs/COMPATIBILITY.md](../../docs/COMPATIBILITY.md)). The host needs the Python runtime that Mercury's build prepares.

## Level 3 (cells CD and CB)

Start the fake model, then run the second test against it, then check:

```sh
python3 verify/chat/mock_model.py --port-file /tmp/t2/port --record-dir /tmp/t2/rec &
cp -r verify/fixture /tmp/t2/home          # make it writable
S5_T2_PACKAGE=<package folder> S5_T2_BASE_URL=http://127.0.0.1:$(cat /tmp/t2/port)/v1 HERMES_HOME=/tmp/t2/home \
  <test binary> plugins::s5_t2::s5_t2_chat --exact --nocapture --test-threads=1 > /tmp/t2/stdout.txt
python3 verify/chat/assess_tier2.py cd /tmp/t2 --data-dir /tmp/t2/home/plugin-data/whiteboard \
  --exit-code 0 --final-text /tmp/t2/stdout.txt
```

For the Python plugin (cell CB) use the plugin folder as `S5_T2_PACKAGE` (its folder name must be `whiteboard`), and set `MERCURY_PYTHON_HOST=<mercury-python-host>`. Without that variable a test build cannot start a Python plugin.

The test prints three lines that start with `S5T2 ` (the final answer, the event count, the tool names) and logs each approval event on stderr. In the default mode Mercury asks for approval four times in one turn, and the test answers yes each time.
