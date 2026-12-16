"""Writes docs/results/DIFFERENCES_PERFORMANCE.md, only tables, from the result CSVs; nothing in it is written by hand.

usage: report.py [--csv FILE]... [--out FILE]   (default: every CSV in benchmarks/results/)
The prose about the numbers lives in docs/results/PERFORMANCE_ANALYSIS.md.
Per (machine, frontend, backend, scenario) the runs of the latest batch (within 30 minutes of the newest) are
reduced to their median, so a re-run of one frontend replaces only its cells.
"""

import argparse
import collections
import csv
import datetime as dt
import pathlib
import statistics
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from frontends import BACKENDS, COMMON, FRONTENDS  # noqa: E402

MIN_OK_RUNS = 2
MIN_BACKENDS = 2

WINDOW = dt.timedelta(minutes=30)
SHORT = {
    "ignored-backend": "ignored API",
    "unsupported": "n/a",
    "build-failed": "no build",
    "skipped": "skipped",
    "timeout": "timeout",
}


def load(paths: Any) -> list[dict[str, str]]:
    rows = []
    for path in paths:
        with Path(path).open(newline="") as handle:
            rows += list(csv.DictReader(handle))
    return rows


def reduce(rows: list[dict[str, str]]) -> Any:
    """{(machine, frontend, backend, scenario): cell} with the median of the latest batch."""
    groups = collections.defaultdict(list)
    for row in rows:
        groups[(row["machine"], row["frontend"], row["backend"], row["scenario"])].append(row)
    cells = {}
    for key, group in groups.items():
        newest = max(dt.datetime.fromisoformat(row["date"]) for row in group)
        batch = [row for row in group if newest - dt.datetime.fromisoformat(row["date"]) <= WINDOW]
        good = [row for row in batch if row["status"] == "ok"]
        if not good:
            cells[key] = {"status": batch[-1]["status"], "note": batch[-1]["note"], "date": batch[-1]["date"]}
            continue

        def number(name: str, good: Any = good) -> list[float]:
            return [float(row[name]) for row in good if row.get(name) not in (None, "")]

        cells[key] = {
            "status": "ok",
            "n": len(good),
            "date": good[-1]["date"],
            "commit": good[-1]["commit"],
            "fps": statistics.median(number("fps")) if number("fps") else None,
            "cpu": statistics.median(number("cpu_percent")) if number("cpu_percent") else None,
            "paint": statistics.median(number("paint_median_ms")) if number("paint_median_ms") else None,
            "rss": statistics.median(number("rss_mib")) if number("rss_mib") else None,
            "paint_p95": statistics.median(number("paint_p95_ms")) if number("paint_p95_ms") else None,
            "paint_worst": statistics.median(number("paint_worst_ms")) if number("paint_worst_ms") else None,
            "gap_p50": statistics.median(number("interval_p50_ms")) if number("interval_p50_ms") else None,
            "gap_p95": statistics.median(number("interval_p95_ms")) if number("interval_p95_ms") else None,
            "gap_max": statistics.median(number("interval_max_ms")) if number("interval_max_ms") else None,
            "graphics": good[-1]["graphics"],
        }
    return cells


LEGEND_CELLS = (
    "Each cell: `frames a second, CPU of one core, peak RSS`. **Bold** = the best of the row as shown, "
    "ties all bold (most frames, except `idle`, where fewer frames are better; least CPU, least memory); CPU and RSS are of the whole process, start-up included, measured the same way for "
    "every frontend. `n/a` = no such backend or scenario, `ignored API` = it ignored the requested "
    "graphics API, `no build` = it did not build, `timeout` = no result within the limit, `-` = not run."
)
LEGEND_TIMES = (
    "Each cell: `median / p95 / max` of the gap between presented frames in ms, the frame time a user sees "
    "(a 60 Hz display with vsync keeps it at 16.7 ms or more). `paint` marks an older zelazo run that only "
    "recorded how long a frame took to paint; it is not compared with gaps. **Bold** = the lowest median of "
    "the row as shown, ties all bold."
)


def shown(value: Any, digits: int = 0) -> Any:
    """A number as the table prints it, so values that read the same compare equal."""
    return round(value, digits)


def bests(cells: Any, scenario: str) -> dict[str, Any] | None:
    """Which of fps, cpu, rss is best in a row of cells, as printed; a lone cell has nothing to beat."""
    ok = [cell for cell in cells if cell is not None and cell["status"] == "ok"]
    if len(ok) < MIN_OK_RUNS:
        return {}

    def pick(name: str, choose: Callable[..., Any]) -> float | None:
        values = [shown(c[name]) for c in ok if c[name] is not None]
        return choose(values) if values else None

    return {"fps": pick("fps", min if scenario == "idle" else max), "cpu": pick("cpu", min), "rss": pick("rss", min)}


def bold(text: str, yes: Any) -> str:
    return f"**{text}**" if yes else text


def show(cell: Any, best: Any) -> str:
    if cell is None:
        return "-"
    if cell["status"] != "ok":
        return SHORT.get(cell["status"], cell["status"])
    parts = [
        bold(f"{cell['fps']:.0f} fps", shown(cell["fps"]) == best.get("fps")) if cell["fps"] is not None else "? fps"
    ]
    if cell["cpu"] is not None:
        parts.append(bold(f"{cell['cpu']:.0f}%", shown(cell["cpu"]) == best.get("cpu")))
    if cell["rss"] is not None:
        parts.append(bold(f"{cell['rss']:.0f} MiB", shown(cell["rss"]) == best.get("rss")))
    return ", ".join(parts)


def time_of(cell: Any) -> tuple[str, float | None]:
    """(text, median as printed or None when it is not a gap between frames) of the frame time of a cell."""
    if cell.get("gap_p50") is not None:
        values, mark = (cell["gap_p50"], cell["gap_p95"], cell["gap_max"]), ""
    elif cell.get("paint") is not None:
        values, mark = (cell["paint"], cell["paint_p95"], cell["paint_worst"]), "paint "
    else:
        return "?", None
    text = mark + " / ".join("?" if value is None else f"{value:.1f}" for value in values) + " ms"
    return text, None if mark else shown(values[0], 1)


def show_times(cell: Any, lowest: float | None) -> str:
    if cell is None:
        return "-"
    if cell["status"] != "ok":
        return SHORT.get(cell["status"], cell["status"])
    text, first = time_of(cell)
    return bold(text, first is not None and first == lowest)


def table(
    title: str, note: str, scenarios: Any, columns: list[str], cell_of: Callable[..., Any], render: Callable[..., Any]
) -> list[str]:
    """`render(row, cell, scenario)` prints one cell of a row."""
    """One markdown table under its title and a note saying what the cells are, or nothing when it would be empty."""
    if not columns or not scenarios:
        return []
    out = [
        title,
        "",
        note,
        "",
        "| scenario | " + " | ".join(columns) + " |",
        "| --- | " + " | ".join("---" for _ in columns) + " |",
    ]
    for scenario in scenarios:
        row = [cell_of(column, scenario) for column in columns]
        out.append(f"| {scenario} | " + " | ".join(render(row, cell, scenario) for cell in row) + " |")
    return [*out, ""]


def machine_tables(machine: Any, cells: Any) -> list[str]:
    mine = {key[1:]: cell for key, cell in cells.items() if key[0] == machine}
    backends = [b for b in BACKENDS if any(key[1] == b for key in mine)]
    frontends = [f for f in FRONTENDS if any(key[0] == f for key in mine)]
    scenarios = [s for s in COMMON if any(key[2] == s for key in mine)]
    stamp = max((cell["date"] for cell in mine.values()), default="")
    out = [f"### {machine}", "", f"Newest run: {stamp}.", ""]
    for backend in backends:
        here = [
            f
            for f in frontends
            if any(
                mine.get((f, backend, s)) is not None and mine[(f, backend, s)]["status"] != "unsupported"
                for s in scenarios
            )
        ]

        def cell_of(f: Any, s: Any, backend: str = backend) -> dict | None:
            return mine.get((f, backend, s))

        out += table(
            f"#### {backend} - {BACKENDS[backend]['what']}",
            LEGEND_CELLS,
            scenarios,
            here,
            cell_of,
            lambda row, cell, scenario: show(cell, bests(row, scenario)),
        )
    out += ["### Frame time", ""]
    for backend in backends:
        here = [
            f
            for f in frontends
            if any(
                mine.get((f, backend, s)) is not None and mine[(f, backend, s)]["status"] != "unsupported"
                for s in scenarios
            )
        ]

        def cell_of(f: Any, s: Any, backend: str = backend) -> dict | None:
            return mine.get((f, backend, s))

        def render(row: Any, cell: Any, scenario: str) -> str:
            lows = [low for c in row if c is not None and c["status"] == "ok" and (low := time_of(c)[1]) is not None]
            # A still screen has no frame time to win with.
            return show_times(cell, min(lows) if len(lows) > 1 and scenario != "idle" else None)

        out += table(f"#### {backend}", LEGEND_TIMES, scenarios, here, cell_of, render)
    return out


def by_backend_table(machine: Any, cells: Any) -> list[str]:
    """zelazo on every backend, every scenario it ran: the CPU renderer against the GPU in one table."""
    mine = {key[2:]: cell for key, cell in cells.items() if key[0] == machine and key[1] == "zelazo"}
    backends = [b for b in BACKENDS if any(key[0] == b for key in mine)]
    names = [name for name in COMMON + FRONTENDS["zelazo"].extra_scenarios if any(key[1] == name for key in mine)]
    if len(backends) < MIN_BACKENDS or not names:
        return []

    def cell_of(b: Any, name: str) -> dict | None:
        return mine.get((b, name))

    return table(
        f"### zelazo by backend: {machine}",
        LEGEND_CELLS,
        names,
        backends,
        cell_of,
        lambda row, cell, scenario: show(cell, bests(row, scenario)),
    )


def allocator_table(machine: Any, cells: Any) -> list[str]:
    """zelazo with the system allocator against the same binary with mimalloc (BEST_PRACTICES.md recommends it to applications)."""
    mine = {key[1:]: cell for key, cell in cells.items() if key[0] == machine}
    names = COMMON + FRONTENDS["zelazo"].extra_scenarios
    out = []
    for backend in BACKENDS:
        pairs = [
            (name, mine.get(("zelazo", backend, name)), mine.get(("zelazo-mimalloc", backend, name))) for name in names
        ]
        pairs = [
            (name, system, other)
            for name, system, other in pairs
            if system and other and system["status"] == other["status"] == "ok" and system["fps"] and other["fps"]
        ]
        if not pairs:
            continue
        out += [f"#### {backend}", "", "| scenario | system | mimalloc | fps |", "| --- | --- | --- | --- |"]
        for name, system, other in pairs:
            change = 100 * (other["fps"] / system["fps"] - 1)
            out.append(f"| {name} | {show(system, {})} | {show(other, {})} | {change:+.0f}% |")
        out.append("")
    if not out:
        return []
    return [
        f"### zelazo by allocator: {machine}",
        "",
        (
            "The same benchmark binary with the system allocator and with "
            "mimalloc as its global allocator; `fps` is the change mimalloc brings (for `idle` fewer is better)."
        ),
        "",
        *out,
    ]


def compile_table() -> list[str]:
    path = ROOT / "spikes/results/compile.tsv"
    if not path.exists():
        return ["(no spikes/results/compile.tsv)"]
    newest = {}
    for row in csv.DictReader(Path(path).read_text().splitlines(), delimiter="\t"):
        newest[row["toolkit"]] = row
    rows = list(newest.values())
    out = [
        "| frontend | clean dev s | dev edit s | clean release s | release edit s | dev bin MB | release bin MB | packages |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    out.extend(
        f"| {row['toolkit']} | {row['clean_dev_s']} | {row['dev_edit_s']} | {row['clean_release_s']} | "
        f"{row['release_edit_s']} | {row['dev_bin_mb']} | {row['release_bin_mb']} | {row['packages']} |"
        for row in rows
    )
    return out


def coverage(cells: Any) -> list[str]:
    total = collections.Counter(cell["status"] for cell in cells.values())
    return ["| status | cells |", "| --- | --- |", *[f"| {k} | {v} |" for k, v in sorted(total.items())]]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--csv", action="append", default=[])
    parser.add_argument("--out", default=str(ROOT / "docs/results/DIFFERENCES_PERFORMANCE.md"))
    args = parser.parse_args()
    paths = args.csv or [str(p) for p in sorted((ROOT / "benchmarks/results").glob("*.csv"))]
    rows = load(paths)
    if not rows and not args.csv:
        print("no CSV in benchmarks/results/: keeping the committed report; run `just benchmark_full` first")
        return
    cells = reduce(rows) if rows else {}
    machines = sorted({key[0] for key in cells})
    out = [
        (
            "<!-- GENERATED by tools/benchmark/report.py (`just benchmark_full`, `just benchmark_report`) from "
            "benchmarks/results/*.csv; do not edit, the prose is in docs/results/PERFORMANCE_ANALYSIS.md -->"
        ),
        "",
        "# Benchmark results (generated)",
        "",
    ]
    if not machines:
        out.append("No runs yet: `just benchmark_full`.")
    for machine in machines:
        out += machine_tables(machine, cells) + by_backend_table(machine, cells) + allocator_table(machine, cells)
    if cells:
        out += [
            "### Coverage",
            "",
            *coverage(cells),
            "",
            "### Build times (spikes/results/compile.tsv)",
            "",
            *compile_table(),
            "",
        ]
    pathlib.Path(args.out).write_text("\n".join(out))
    print(f"wrote {args.out} from {len(rows)} runs in {len(paths)} files")


main()
