"""Every scenario of one frontend under `perf`: what is slow, scenario by scenario.

usage: perf_run.py FRONTEND [--backend B] [--scenario S]... [--seconds N] [--no-build] [--out DIR]
Writes DIR/<frontend>-<backend>-<scenario>.txt (the run's numbers, the hottest functions by their own time and by
the time with what they call) and DIR/<frontend>-<backend>.md, one table over the scenarios (default DIR is
benchmarks/perf/, not in git). zelazo is built with the `rdebug` profile (release with debug info), so perf can name
lines; the spikes are profiled as the matrix builds them.
Do not run it while something else measures: perf adds load of its own.
"""

import argparse
import os
import pathlib
import re
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

from frontends import Frontend

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import run
from frontends import BACKENDS, FRONTENDS, ROOT

TOP = 30
WIDTH = 170


def build(frontend: Frontend) -> Any:
    if frontend.kind == "zelazo":
        command = frontend.build_command("rdebug")
        binary = frontend.target / "rdebug" / "benchmarks"
    else:
        command = frontend.build_command()
        binary = frontend.binary
    print("== build", " ".join(command), flush=True)
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        sys.exit("build failed: " + (done.stderr.strip().splitlines() or ["?"])[-1])
    return binary


def report(data: Path, children: Any) -> list[str]:
    command = ["perf", "report", "-i", str(data), "--sort", "sym", "--stdio", "--no-call-graph"]
    command.append("--children" if children else "--no-children")
    done = subprocess.run(command, capture_output=True, text=True, check=False)
    rows = [line.rstrip()[:WIDTH] for line in done.stdout.splitlines() if re.match(r"^\s+[\d.]+%", line)]
    return rows[:TOP]


def profile(
    frontend: Frontend, backend: str, scenario: str, seconds: float, binary: Path, display: str, out_dir: Path
) -> dict[str, Any]:
    out_json = ROOT / "tmp/benchmark/raw" / f"perf-{frontend.name}-{backend}-{scenario}.json"
    out_json.parent.mkdir(parents=True, exist_ok=True)
    command = frontend.command(scenario, backend, seconds, out_json)
    command[0] = str(binary)
    data = ROOT / "tmp/benchmark" / f"perf-{frontend.name}-{backend}-{scenario}.data"
    perf = ["perf", "record", "-F", "400", "--call-graph", "dwarf,16384", "-o", str(data), "--", *command]
    env = run.environment(frontend, backend, display)
    started = time.time()
    done = subprocess.run(
        perf, env=env, cwd=ROOT, capture_output=True, text=True, timeout=seconds * 4 + 90, check=False
    )
    wall = time.time() - started
    if done.returncode != 0 or not data.exists():
        return {"status": "failed", "note": (done.stderr.strip().splitlines() or ["?"])[-1][:200]}
    if frontend.kind == "zelazo":
        row = frontend.parse_single(done.stdout, scenario)
    else:
        row = frontend.parse(done.stdout, out_json, scenario)
    row = {**row, "status": "ok", "wall": wall}
    text = [
        (
            f"{frontend.name} / {backend} / {scenario}: fps={row.get('fps', '?')} wall={wall:.1f}s "
            f"paint median={row.get('paint_median_ms', '?')} ms worst={row.get('paint_worst_ms', '?')} ms"
        ),
        "",
        "by own time:",
        *report(data, children=False),
        "",
        "by time with what the function calls:",
        *report(data, children=True),
    ]
    (out_dir / f"{frontend.name}-{backend}-{scenario}.txt").write_text("\n".join(text) + "\n")
    row["top"] = report(data, children=False)[:3]
    data.unlink(missing_ok=True)
    return row


def symbol(line: str) -> str:
    percent, _, name = line.strip().partition("[.]")
    return f"{percent.strip()} {name.strip()[:60]}" if name else line.strip()[:70]


def check_perf() -> None:
    probe = subprocess.run(
        ["perf", "record", "-o", "/dev/null", "--", "true"], capture_output=True, text=True, check=False
    )
    if probe.returncode == 0:
        return
    paranoid = pathlib.Path("/proc/sys/kernel/perf_event_paranoid").read_text().strip()
    sys.exit(
        f"perf cannot record (kernel.perf_event_paranoid = {paranoid}); allow it until reboot with "
        f"`sudo sysctl kernel.perf_event_paranoid=1`\n{probe.stderr.strip()}"
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("frontend")
    parser.add_argument("--backend", default="")
    parser.add_argument("--scenario", action="append", default=[])
    parser.add_argument("--seconds", type=float, default=4.0)
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--out", default=str(ROOT / "benchmarks/perf"))
    args = parser.parse_args()
    if args.frontend not in FRONTENDS:
        sys.exit(f"unknown frontend {args.frontend}: {', '.join(FRONTENDS)}")
    frontend = FRONTENDS[args.frontend]
    backend = args.backend or ("vulkan" if os.environ.get("DISPLAY") else "lavapipe")
    if backend not in BACKENDS or backend in frontend.no_backends:
        sys.exit(f"{frontend.name} cannot run on {backend}")
    scenarios = args.scenario or frontend.scenarios + frontend.extra_scenarios
    check_perf()
    if args.no_build:
        binary = frontend.target / "rdebug" / "benchmarks" if frontend.kind == "zelazo" else frontend.binary
    else:
        binary = build(frontend)
    out_dir = pathlib.Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    xvfb, display = (None, "") if BACKENDS[backend]["display"] == "real" else run.start_xvfb()
    table = ["| scenario | fps | wall s | hottest by own time |", "| --- | --- | --- | --- |"]
    try:
        for index, scenario in enumerate(scenarios, 1):
            print(
                f"[{index}/{len(scenarios)}] {frontend.name} / {backend} / {scenario} under perf ...",
                end=" ",
                flush=True,
            )
            try:
                row = profile(frontend, backend, scenario, args.seconds, binary, display, out_dir)
            except subprocess.TimeoutExpired:
                row = {"status": "timeout"}
            print(row["status"] if row["status"] != "ok" else f"fps={row.get('fps', '?')}", flush=True)
            if row["status"] == "ok":
                top = "<br>".join(symbol(line) for line in row.get("top", []))
                table.append(f"| {scenario} | {row.get('fps', '?')} | {row['wall']:.1f} | {top} |")
            else:
                table.append(f"| {scenario} | {row['status']} | | {row.get('note', '')} |")
    finally:
        if xvfb:
            xvfb.kill()
            xvfb.wait()
    (out_dir / f"{frontend.name}-{backend}.md").write_text("\n".join(table) + "\n")
    print(f"written to {out_dir}: one .txt per scenario and {frontend.name}-{backend}.md")
    return 0


if __name__ == "__main__":
    sys.exit(main())
