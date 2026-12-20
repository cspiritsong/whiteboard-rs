# How it works

## The package

`whiteboard-rs` is an Agent Plugins v1 package:

- `plugin.json` names the package.
- `mcp.json` declares one stdio MCP server, started as `./bin/whiteboard-rs` from the package folder. It declares one optional environment entry, `WHITEBOARD_DATA_DIR`.
- `bin/whiteboard-rs` is the server. It is not committed. You build it (see the README).

The server reads one JSON-RPC message per input line on stdin and writes one flushed reply per request line on stdout. Notifications get no reply. Blank lines and input that is not a JSON object are ignored (malformed input is logged to stderr). At the end of input the server exits with code 0.

## The four tools

The tool names, parameters and descriptions are the same as in the Python plugin. The model sees the same text.

| Tool | What it does |
|---|---|
| `whiteboard_list` | Lists the boards that the person has made visible: name, id, layout, sections, how many notes, when updated. |
| `whiteboard_read` | Reads one board, by id or by name, with its notes. |
| `whiteboard_propose` | Sends proposed changes to one board: new notes, groups, action items, results. A proposal never touches the board. It goes to an inbox, and the person reviews each change in the Whiteboard page. |
| `whiteboard_create` | Opens a new board from a plan (a route, columns or a map). It never changes an existing board. The new board is also an inbox entry. |

Chat access to Whiteboard starts switched off. The person turns it on in the Whiteboard page. Until then the tools answer with a plain explanation (`ok: false`), as the Python plugin does.

## Results and errors

A tool answers with one text result that holds a JSON object. A tool-level problem (no such board, too many notes, chat access off) is a normal result with `"ok": false` and a message that the model can act on. A raised failure (for example a board file with a broken field) is an MCP result with `isError: true`. The server is written not to panic (production code may not use `unwrap`, `expect` or `panic!`; the lints enforce that), and it stays alive after a failure.

## Where data lives

The server looks for the Whiteboard data folder at every call, in this order:

1. the non-empty `WHITEBOARD_DATA_DIR`;
2. the non-empty `HERMES_HOME/plugin-data/whiteboard`;
3. `HOME/.hermes/plugin-data/whiteboard`;
4. with no `HOME`, `./.hermes/plugin-data/whiteboard`.

Empty values fall through. A value that still contains `${` is treated as not set. This matters because Mercury does not expand `${NAME}` in `mcp.json`, so the server receives the literal text. Each real tool call creates the data folder and `boards/`. The `inbox/` folder is created only when a submission is ready to be written. Existing board files are never changed.

## Time and ids

The `updated` text of a board follows the `TZ` variable and the system zone files (through `chrono`), formatted to the minute. New entry ids are `w` plus the first 12 lower-case hex digits of a version 4 UUID.

## Matching the Python behaviour

The Rust code matches the Python plugin in small details that a model or a user could notice. Examples: how text is cut to a limit (Python counts characters, not bytes); which characters count as white space (`str.strip()` in Python treats more characters as space than Rust does); the Python `repr` of a string in an error message; the order of equal items when boards are sorted; how a value of the wrong type (a number or a boolean where a string is expected) is turned into text or refused. These live in `src/pystr.rs` and are checked by the oracle (see [TESTING.md](TESTING.md)). The mutation script and `cargo-mutants` show that the checks notice a change in each of them.

## What a call cannot know: the session id

A Python plugin tool receives a session id from the host. An MCP call carries none. So three features that link a board to a chat are not available through the server: a board linked to this chat, status updates on a note without review, and the `chat` key on a new board. The server behaves as the Python code does when it has no session. This is a limit of the MCP route, not of Rust.

## Code layout

| File | What |
|---|---|
| `src/main.rs`, `src/lib.rs`, `src/rpc.rs` | the process entry; the module list and the error type; the JSON-RPC loop |
| `src/schemas.rs` | the tool schemas and descriptions (the text the model sees) |
| `src/tools.rs`, `src/propose.rs` | the four tools |
| `src/store.rs` | data folder, board files, ids, clock; files are written through a temporary file and a rename |
| `src/pystr.rs` | Python-compatible string rules |

The crate forbids `unsafe`, and it denies `unwrap`, `expect`, `panic!`, `todo!`, `dbg!`, muted lints and dropped results (see `Cargo.toml`). Tests may unwrap.
