#!/usr/bin/env bash
# Prove that the oracle can fail: run it against the reference server with 14 deliberate faults, one by one.
# Every fault must fail at least one check, and the clean server must pass.
# Usage: verify/run-mutants.sh <output folder>      Afterwards read <output folder>/exits.txt: each fault must show exit=1, "_clean" must show exit=0.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
OUT=$(realpath -m "${1:?output folder}")
exec bash "$HERE/oracle/mutants.sh" "$OUT"
