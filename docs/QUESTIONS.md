# Open questions for the host maintainers

These are things that we saw and could not decide ourselves. Each one has the facts, what we did for now, and the options that we can see. They are questions, not demands. The people who run the hosts know their intent better than we do.

## For Mercury

### Q1. Is the error flag on results with an `"error"` key intended?

*Facts.* Mercury's Python host sets `isError: true` on every tool result whose parsed JSON object contains an `"error"` key (`crates/python-host/src/host.py`, line 559 at `1ab0ffd1`). In this suite that is all 72 of 142 parity refusals (each carries both `"ok": false` and `"error"`, such as "No board matches 'zzz'" or "Chat access is off"; zero `ok: true` parity results contain `"error"`). The text and the files are equal to what the plugin does under stock Hermes. A tool that comes from an MCP server (the Rust package) gets no such flag from Mercury.

*What we did.* The Rust server returns `isError: false` for these ordinary refusals, as the Python function does. We added an opt-in oracle option (`--allow-iserror-on-ok-false`) so that the comparison can look past the flag.

*Options.* (a) It is intended: then plugin authors should know that a refusal that is returned as data reads as an error in Mercury. (b) It is a side effect: the Python host could pass the result through unchanged. (c) Plugins could set the flag themselves. We have no preference.

### Q1b. Is it on purpose that `${NAME}` is not expanded in `mcp.json`?

*Facts.* Stock Hermes expands `${NAME}` in the `env` block of `mcp.json` from its own environment, and drops an entry whose variable is not set. Mercury expands `${PLUGIN_ROOT}`, `${PLUGIN_DATA}` and `${config.X}` (`crates/engine/src/plugins.rs`, lines 1407 and 1408 at `1ab0ffd1`), so a `${NAME}` arrives in the server as that literal text, and the entry's own value wins over the host's value. A test in this repository (`tests/proc_mercury_env.rs`) starts the binary the way Mercury would.

*What we did.* The package declares one optional entry, `WHITEBOARD_DATA_DIR`, and the server treats any value that still contains `${` as not set. So it works on both hosts.

*Options.* (a) It is intended: then a package author should know that only the three forms above are expanded. (b) It is not intended, and Mercury could expand `${NAME}` like stock Hermes. We only ask.

### Q2. What should a headless turn do about approval for plugin tools?

*Facts.* In Mercury's default mode (`smart`), a turn that runs without a person asked for approval before each of four plugin tool calls. The test harness answered yes. Without an answer, an unattended turn would wait or deny. Stock Hermes asked nothing for the same tools.

*What we did.* The test answers each approval event with yes and records how many there were (4 in each turn).

*Options.* Is there a setting, a plugin capability, or a trust level for plugin tools? Two of the Whiteboard tools (`list`, `read`) are read-only; `propose` queues changes in an inbox for a person to review; `create` queues a new board in the inbox for the Whiteboard page to open (none of the four edits an existing board file directly). Whether that justifies a lighter policy is your call.

## For both hosts

### Q3. Should a host forward `TZ` to a plugin server?

*Facts.* Neither host passes `TZ` to an MCP server. A Python plugin runs inside the host process and follows the host's `TZ`. A native server uses the system zone. The two differ only when `TZ` is set for the host alone.

*What we did.* Nothing. The package declares no `TZ` entry. We documented it.

*Options.* (a) Leave it. (b) Each host adds `TZ` to the small set of variables that it passes. (c) The package declares `"TZ": "${TZ}"` in `mcp.json`: stock Hermes would forward it when set, and Mercury (which does not expand `${NAME}`) would pass the literal text, which the server would ignore. We would add that only if you think it is useful.

### Q4. How should a native binary travel in a plugin package?

*Facts.* An Agent Plugins v1 package is a folder with `plugin.json` and `mcp.json`. A git install clones the repository and nothing else. A compiled server is not in the repository, so a user has to build it or copy it in. That is the main obstacle for native plugins.

*Options we can see.* A release asset that the installer downloads; a per-platform key in the manifest that names the asset; a build step that the installer runs; or "native plugins are out of scope". We have no preference and we do not know what each host plans.

### Q5. The session id

*Facts.* A tool call through MCP carries no session id. Three chat-link features of the Python plugin therefore do not work through an MCP server: a board linked to this chat, status updates on a note without review, and the `chat` key on a new board.

*Question.* Is there, or will there be, a standard way for a host to give an MCP server the session id (for example in call metadata)? We built nothing around this.

## About the Mercury test modules

`verify/mercury/` holds two test modules for Mercury's engine crate, as a patch for commit `1ab0ffd1`. They let a test call Mercury's own install, connect and chat code, which are private. They are lab tools. We do not propose them for Mercury's core, and we would not want to add anything to Mercury that the maintainers have not asked for. If a contained, removable form of such a test would help the project, we are glad to shape it as you wish.
