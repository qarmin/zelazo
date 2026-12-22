#!/usr/bin/env bash
# Runs the perf scenarios of a zelazo application (`docs/WORKFLOW.md`, "Perf scenarios"; call it from the application's
# directory, usually from a `scripts/perf.sh` wrapper that passes the path of this file):
#   perf.sh BINARY_NAME [args of the scenarios: --results N, --only KEY...]
# Without a window: examples/perf_scenarios.rs in the harness (CPU renderer), under samply when the kernel allows it.
# With WINDOW=1: scripts/perf_window.py drives the real window through its control socket. Output: tmp/perf/<time>/,
# tmp/perf/last points at it. BASELINE=<dir> adds the ratio to an earlier run to the summary; NO_PROFILE=1 skips samply.
set -euo pipefail
shared="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
binary_name="$1"; shift

dir="tmp/perf/$(date +%Y%m%d_%H%M%S)"
mkdir -p "$dir"
ln -sfn "$(basename "$dir")" tmp/perf/last
profile="${PERF_PROFILE:-rdebug}"

if [[ "${WINDOW:-0}" == 1 ]]; then
    cargo build --profile "$profile"
    python3 -I scripts/perf_window.py "target/$profile/$binary_name" "$dir" "$@" 2>&1 | tee "$dir/run.log" >&2 || true
else
    cargo build --profile "$profile" --example perf_scenarios
    bin="target/$profile/examples/perf_scenarios"
    paranoid=$(cat /proc/sys/kernel/perf_event_paranoid 2>/dev/null || echo 3)
    if [[ "${NO_PROFILE:-0}" != 1 && "$paranoid" -le 1 ]] && command -v samply >/dev/null; then
        samply record --save-only --unstable-presymbolicate -o "$dir/profile.json.gz" -- "$bin" --out "$dir" "$@" 2>&1 | tee "$dir/run.log" >&2 || true
    else
        echo "no samply profile (NO_PROFILE=1, samply missing or perf_event_paranoid=$paranoid > 1): only step times" >&2
        "$bin" --out "$dir" "$@" 2>&1 | tee "$dir/run.log" >&2 || true
    fi
fi

baseline=()
[[ -n "${BASELINE:-}" ]] && baseline=(--baseline "$BASELINE")
python3 -I "$shared/summary.py" "$dir" "${baseline[@]}" | tee "$dir/summary.txt"
echo "perf: $dir" >&2
[[ -f "$dir/profile.json.gz" ]] && echo "profile: samply load $dir/profile.json.gz" >&2
exit 0
