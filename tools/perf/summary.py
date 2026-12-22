"""Summarises a run of a scenario (steps.tsv of `StepRecorder` or driver.py): per group and phase the median, p95 and max of a step, the slowest first.
Usage: summary.py DIR [--baseline DIR] [--top N]"""

import argparse
import csv
import json
from collections import defaultdict
from pathlib import Path

FRAME_BUDGET_US = 16_700
STAGES = ("view_us", "layout_us", "scene_us", "raster_us")


def load(directory: Path) -> dict[tuple[str, str], list[dict[str, int | str]]]:
    groups: dict[tuple[str, str], list[dict[str, int | str]]] = defaultdict(list)
    with (directory / "steps.tsv").open() as file:
        for row in csv.DictReader(file, delimiter="\t"):
            groups[(row["group"], row["phase"])].append(row)
    return groups


def percentile(values: list[int], share: float) -> int:
    ordered = sorted(values)
    return ordered[min(int(len(ordered) * share), len(ordered) - 1)]


def stats(rows: list[dict[str, int | str]]) -> dict[str, int | str]:
    walls = [int(row["wall_us"]) for row in rows]
    worst = max(rows, key=lambda row: int(row["wall_us"]))
    stage = max(STAGES, key=lambda name: int(worst[name]))
    return {
        "n": len(rows),
        "median": percentile(walls, 0.5),
        "p95": percentile(walls, 0.95),
        "max": max(walls),
        "total": sum(walls),
        "failed": sum(1 for row in rows if row["ok"] != "1"),
        "stage": f"{stage[:-3]}={worst[stage]}",
    }


def window_frames(directory: Path) -> None:
    frames = directory / "capture" / "frames.jsonl"
    if not frames.exists():
        return
    totals = sorted(json.loads(line)["total_us"] for line in frames.read_text().splitlines() if line)
    if not totals:
        return
    print(f"\nframes of the real window (capture/frames.jsonl): {len(totals)}")
    for name, share in (("median", 0.5), ("p95", 0.95), ("p99", 0.99), ("max", 1.0)):
        print(f"  {name:6} {percentile(totals, share) / 1000:8.2f} ms")
    print("  the slowest with their messages: capture_summary.py " + str(directory / "capture"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--top", type=int, default=40)
    args = parser.parse_args()

    current = {key: stats(rows) for key, rows in load(args.directory).items()}
    before = {key: stats(rows) for key, rows in load(args.baseline).items()} if args.baseline else {}

    ordered = sorted(current.items(), key=lambda item: -int(item[1]["max"]))
    print(
        f"steps: {sum(int(s['n']) for s in current.values())}, failed: {sum(int(s['failed']) for s in current.values())}"
    )
    print(f"slowest phases by max (ms; '!' over a {FRAME_BUDGET_US / 1000:.1f} ms frame; stage of the slowest step)")
    print(
        f"{'group':18} {'phase':22} {'n':>4} {'median':>9} {'p95':>9} {'max':>9}  {'worst stage (us)':18} {'fail':>4} {'vs base':>9}"
    )
    for (group, phase), stat in ordered[: args.top]:
        flag = "!" if int(stat["max"]) > FRAME_BUDGET_US else " "
        delta = ""
        if (group, phase) in before:
            delta = f"{int(stat['max']) / max(int(before[(group, phase)]['max']), 1):8.2f}x"
        print(
            f"{group:18} {phase:22} {stat['n']:>4} {int(stat['median']) / 1000:9.2f} {int(stat['p95']) / 1000:9.2f} "
            f"{int(stat['max']) / 1000:9.2f}{flag} {stat['stage']:18} {stat['failed']:>4} {delta:>9}"
        )
    failing = [(key, stat) for key, stat in current.items() if int(stat["failed"]) > 0]
    if failing:
        print(
            "phases with failed steps (a selector that was not there): "
            + ", ".join(f"{t}/{p}" for (t, p), _ in failing)
        )
    window_frames(args.directory)


main()
