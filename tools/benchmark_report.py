"""The report of one stable_benchmark run: A-B-A medians per scenario, the noise the two A runs show, and warnings
for changes larger than that noise (at least 5%). Counters are exact and must not change silently.

usage: benchmark_report.py RUN_DIR BASE_NAME
"""

import json
import sys
from pathlib import Path
from typing import Any

EXPECTED_ARGC = 3


def load(path: str) -> dict[str, Any]:
    with Path(path).open() as file:
        return {entry["name"]: entry for entry in map(json.loads, filter(str.strip, file))}


def main(run: str, base: str) -> None:
    a1, b, a2 = (load(str(Path(run, name))) for name in ("a1.jsonl", "b.jsonl", "a2.jsonl"))
    lines = [
        f"# Benchmark: {base} (A) against the working tree (B), A-B-A",
        "",
        "| scenario | A ms | B ms | change | A noise | verdict |",
        "|---|---|---|---|---|---|",
    ]
    warnings = []
    for name, first in a1.items():
        second, change = a2.get(name), b.get(name)
        if not second or not change:
            lines.append(f"| {name} | | | | | missing in one run |")
            continue
        base_ms = (first["median_ms"] + second["median_ms"]) / 2
        noise = abs(first["median_ms"] - second["median_ms"]) / base_ms * 100 if base_ms else 0.0
        delta = (change["median_ms"] - base_ms) / base_ms * 100 if base_ms else 0.0
        limit = max(5.0, 2 * noise)
        verdict = "ok"
        if abs(delta) > limit:
            verdict = "slower" if delta > 0 else "faster"
            warnings.append(f"{name}: {delta:+.1f}% (noise {noise:.1f}%)")
        if first["counters"] != change["counters"]:
            verdict += ", counters changed"
            warnings.append(f"{name}: counters {first['counters']} -> {change['counters']}")
        lines.append(
            f"| {name} | {base_ms:.2f} | {change['median_ms']:.2f} | {delta:+.1f}% | {noise:.1f}% | {verdict} |"
        )
    lines.append("")
    lines.extend(f"- WARNING {warning}" for warning in warnings) if warnings else lines.append("No warnings.")
    print("\n".join(lines))


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        print(__doc__)
        sys.exit(2)
    main(sys.argv[1], sys.argv[2])
