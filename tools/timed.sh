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
# awk, not bc: Git Bash on Windows has no bc.
seconds=$(awk -v start="$start" -v end="$end" 'BEGIN { printf "%.1f", end - start }')
printf '%s\t%s\t%s\t%d\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$label" "$seconds" "$code" >>"$log"
exit "$code"
