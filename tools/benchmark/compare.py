"""The newest run of every cell of the result CSVs against the run before it: what got faster and what got slower.

usage: compare.py [--csv FILE]... [--threshold 0.15] [--frontend NAME]...
A batch is the rows of a cell that are within 30 minutes of each other; the newest batch is compared with the one
before it by the median of the frames a second. Prints the cells that moved by more than the threshold, the slowdowns
first, and exits 1 when there is a slowdown (so a script can stop on a regression).
"""

import argparse
import collections
import csv
import datetime as dt
import pathlib
import statistics
import sys
from typing import Any

MIN_RUNS_TO_COMPARE = 2

ROOT = pathlib.Path(__file__).resolve().parents[2]
GAP = dt.timedelta(minutes=30)


def load(paths: Any) -> list[dict[str, str]]:
    rows = []
    for path in paths:
        with pathlib.Path(path).open(newline="") as handle:
            rows += [row for row in csv.DictReader(handle) if row["status"] == "ok" and row["fps"] not in ("", None)]
    return rows


def batches(rows: Any) -> list[list[dict[str, str]]]:
    """Lists of rows, oldest batch first, split where two rows are more than GAP apart."""
    ordered = sorted(rows, key=lambda row: row["date"])
    out, current, last = [], [], None
    for row in ordered:
        moment = dt.datetime.fromisoformat(row["date"])
        if last is not None and moment - last > GAP:
            out.append(current)
            current = []
        current.append(row)
        last = moment
    return out + ([current] if current else [])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--csv", action="append", default=[])
    parser.add_argument("--threshold", type=float, default=0.15)
    parser.add_argument("--frontend", action="append", default=[])
    args = parser.parse_args()
    paths = args.csv or [str(path) for path in sorted((ROOT / "benchmarks/results").glob("*.csv"))]
    cells = collections.defaultdict(list)
    for row in load(paths):
        if not args.frontend or row["frontend"] in args.frontend:
            cells[(row["machine"], row["frontend"], row["backend"], row["scenario"])].append(row)
    moved = []
    for key, rows in cells.items():
        runs = batches(rows)
        if len(runs) < MIN_RUNS_TO_COMPARE:
            continue
        before, after = (statistics.median(float(row["fps"]) for row in run) for run in runs[-2:])
        if before > 0 and abs(after / before - 1) > args.threshold:
            moved.append((after / before, key, before, after, runs[-1][-1]["commit"], runs[-2][-1]["commit"]))
    if not moved:
        print(f"nothing moved by more than {args.threshold:.0%}")
        return 0
    moved.sort(key=lambda item: item[0])
    print("| ratio | frontend | backend | scenario | before fps | after fps | commits |")
    print("| --- | --- | --- | --- | --- | --- | --- |")
    for ratio, (_, frontend, backend, scenario), before, after, new_commit, old_commit in moved:
        print(
            f"| {ratio:.2f}x | {frontend} | {backend} | {scenario} | {before:.1f} | {after:.1f} | {old_commit} -> {new_commit} |"
        )
    return 1 if moved[0][0] < 1 - args.threshold else 0


sys.exit(main())
