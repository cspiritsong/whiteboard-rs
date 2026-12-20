# verify/results: the raw results

These are the outputs of the runs that the tables in the README and in [docs/COMPATIBILITY.md](../../docs/COMPATIBILITY.md) are based on. Private paths of the machines that ran them were replaced by placeholders (`<run-home>`, `/home/<user>`); nothing else was changed.

## tier1/: level 2 (166 tool calls, compared with the Python original)

Each run has a `.txt` (the oracle's printed output; the last line is the result) and a `.json` (every case, with its class and result). Read the last line: `RESULT N a/b  P c/d  R e/f`.

| File | Cell | Result |
|---|---|---|
| `AB-stock-hermes-python` | AB | N 15/15, P 142/142, R 9/9 |
| `AD-stock-hermes-rust` | AD | N 15/15, P 140/142, R 9/9. The two misses are `list/tz-kuala-lumpur` and `list/tz-new-york`. |
| `CB-mercury-python-strict` | CB, the oracle in its default strict mode | N 15/15, P 70/142, R 9/9. All 72 misses have one cause: Mercury's Python host sets `isError: true` on a result whose text holds `"ok": false`. |
| `CB-mercury-python-with-iserror-option` | CB, with `--allow-iserror-on-ok-false` | N 15/15, P 142/142, R 9/9, and the line `flagged-ok-false 72` |
| `CD-mercury-rust` | CD | N 15/15, P 140/142, R 9/9. The same two time-zone misses as AD. |
| `control-CD-stub-package` | CD bridge, a package whose server exits at once | every case fails. The bridge prints its own reason: `0 live connection(s), 0 of 4 tools found`. |
| `control-CD-wrong-answer-package` | CD bridge, the reference server with one fault (a title limit of 79) | fails exactly two create cases (`create/name-cut-80`, `create/section-fields`) |

## tier2/: level 3 (one real agent turn against the scripted fake model)

One folder for each run.

| Folder | Cell | Assessor result |
|---|---|---|
| `AB-stock-hermes-python` | AB | 10 of 10 |
| `AD-stock-hermes-rust` | AD | 11 of 11 (equal to AB) |
| `CB-mercury-python` | CB | 11 of 11 (equal to AB) |
| `CD-mercury-rust` | CD | 11 of 11 (equal to AB) |
| `control-clean-reference-server-on-mercury` | a clean reference server on Mercury | 11 of 11 (it must pass) |
| `control-wrong-answer-on-mercury` | the same server with one fault (`read` says `linked_to_this_chat` is true) | 10 of 11: only the comparison with AB fails, on `list` and `read` |
| `control-stub-on-mercury` | a package whose server exits at once, on Mercury | 2 of 11. The fake model reports the tools as missing. |
| `control-stub-on-stock-hermes` | the same stub, on stock Hermes | 2 of 10 |

Inside a folder: `assessor-output.txt` (what the checker printed), `assess.json` (every check, the normalised results, and how many results had the host's envelope), `rec/requests.jsonl` (one line for each request that the host sent to the fake model, with the tool results it carried), `rec/req-NNN.json` (the full body of each request), and the host's own stdout and stderr. Mercury folders also hold `data/` (the files that the plugin wrote into the fixture profile).

The request bodies include the host's whole system prompt, so they show exactly what each host told the model. They are large. `requests.jsonl` is the part to read first.
