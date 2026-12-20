#!/usr/bin/env bash
# Prove the oracle: run it against the reference server with each deliberate mutant. Every mutant must FAIL at least one check,
# and the unmutated server must pass. Usage: mutants.sh <outdir>
set -u
cd "$(dirname "$0")"
OUT=${1:?outdir}; mkdir -p "$OUT"
MUTANTS="cut_bytes split_space_only rust_whitespace unstable_ties prefix_first inbox_limit_51 status_allowed no_mkdir_boards summary_message title_cut_79 gmtime crash_on_odd swallow_raise iserror_on_ok_false"
run_one() { m=$1; python3 oracle.py --server "env MUTANT=$m python3 -B fake_server.py" > "$2/$m.txt" 2>&1; echo "$m exit=$?" >> "$2/exits.txt"; }
export -f run_one
rm -f "$OUT/exits.txt"
printf '%s\n' $MUTANTS | xargs -P 4 -I{} bash -c 'run_one {} '"$OUT"
python3 oracle.py --server "python3 -B fake_server.py" > "$OUT/_clean.txt" 2>&1; echo "_clean exit=$?" >> "$OUT/exits.txt"
echo "MUTANTS-DONE"
