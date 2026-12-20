#!/usr/bin/env bash
# Run the differential oracle against a whiteboard-rs binary: all 192 cases.
# Usage: verify/run-oracle.sh <path of the whiteboard-rs binary> [more oracle options, e.g. --only list/]
# Needs python3 only. The reference is verify/ref (the Python original).
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
BIN=$(readlink -f "${1:?path of the whiteboard-rs binary}"); shift
test -x "$BIN" || { echo "not an executable file: $BIN" >&2; exit 2; }
# The oracle starts the server from a temporary folder, so the path must be absolute.
exec python3 -B "$HERE/oracle/oracle.py" --server "$(printf %q "$BIN")" --ref "$HERE/ref" "$@"
