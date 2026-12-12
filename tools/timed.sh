#!/usr/bin/env bash
# Usage: tools/timed.sh <label> <command...>
# Runs the command and appends "date, label, seconds, exit code" to tmp/logs/timings.tsv; keeps the command's exit code.
set -u
label="$1"
shift
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
log="$root/tmp/logs/timings.tsv"
mkdir -p "$(dirname "$log")"
start=$(date +%s.%N)
"$@"
code=$?
end=$(date +%s.%N)
printf '%s\t%s\t%.1f\t%d\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$label" "$(echo "$end - $start" | bc)" "$code" >>"$log"
exit "$code"
