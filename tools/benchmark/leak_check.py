"""Runs a scenario for a while and fits a line to the resident memory of the process: a steady growth is a leak.

usage: leak_check.py [--frontend NAME]... [--scenario NAME]... [--backend ID] [--seconds 60] [--limit 20]
RSS is read from /proc every second; the first 5 seconds (start, caches filling) are left out of the fit. Prints one
line per run with the growth in MiB a minute and exits 1 when one is over the limit (default 20 MiB a minute).
Runs shorter than a minute can report the first filling of caches as growth (Slint at 25 s: +33 MiB/min, at 75 s: 0).
"""

import argparse
import pathlib
import subprocess
import sys
import time
from typing import Any

from frontends import Frontend

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import run as runner
from frontends import FRONTENDS, ROOT

MIN_SLOPE_POINTS = 3

WARMUP = 5.0


def rss_mib(pid: int) -> float | None:
    try:
        with pathlib.Path(f"/proc/{pid}/status").open() as status:
            for line in status:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1]) / 1024
    except OSError:
        pass
    return None


def slope(points: Any) -> float:
    """Least squares slope of (seconds, MiB) in MiB per minute."""
    n = len(points)
    if n < MIN_SLOPE_POINTS:
        return 0.0
    mean_x = sum(x for x, _ in points) / n
    mean_y = sum(y for _, y in points) / n
    denominator = sum((x - mean_x) ** 2 for x, _ in points)
    return 60 * sum((x - mean_x) * (y - mean_y) for x, y in points) / denominator if denominator else 0.0


def check(frontend: Frontend, scenario: str, backend: str, seconds: float) -> tuple[float, float, int]:
    xvfb, display = runner.start_xvfb()
    try:
        env = runner.environment(frontend, backend, display)
        out = ROOT / "tmp/benchmark/raw" / f"leak-{frontend.name}-{scenario}.json"
        if frontend.kind == "zelazo":
            command = frontend.batch_command([scenario], seconds)
        else:
            command = frontend.command(scenario, backend, seconds, out)
        process = subprocess.Popen(command, env=env, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        started, points = time.time(), []
        while process.poll() is None:
            time.sleep(1.0)
            value = rss_mib(process.pid)
            if value is not None:
                points.append((time.time() - started, value))
        fit = [(x, y) for x, y in points if x >= WARMUP]
        return slope(fit), points[-1][1] if points else 0.0, len(points)
    finally:
        xvfb.kill()
        xvfb.wait()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--frontend", action="append", default=[])
    parser.add_argument("--scenario", action="append", default=[])
    parser.add_argument("--backend", default="lavapipe")
    parser.add_argument("--seconds", type=float, default=60.0)
    parser.add_argument("--limit", type=float, default=20.0)
    args = parser.parse_args()
    leaking = False
    for name in args.frontend or ["zelazo"]:
        frontend = FRONTENDS[name]
        for scenario in args.scenario or ["ui_full_1000"]:
            if scenario not in frontend.scenarios + frontend.extra_scenarios:
                continue
            growth, last, samples = check(frontend, scenario, args.backend, args.seconds)
            flag = "LEAK?" if growth > args.limit else "ok"
            leaking |= growth > args.limit
            print(
                f"{name:8} {args.backend:10} {scenario:18} {growth:+7.1f} MiB/min, {last:6.0f} MiB at the end ({samples} samples) {flag}",
                flush=True,
            )
    return 1 if leaking else 0


sys.exit(main())
