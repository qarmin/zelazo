"""Screenshots of every benchmark job grouped by scenario: is each scenario really showing what it claims to measure?

usage: screens.py [--scenario S]... [--frontend F]... [--backend B]... [--at SECONDS]... [--jobs N] [--no-build]
                  [--out DIR]
Every frontend x backend x scenario runs on a private Xvfb (real-GPU backends too, Mesa presents to Xvfb), its window is
captured `--at` seconds after the start (default 0.5 and 2, so a still and a changing picture can be told apart) and
written to <out>/<scenario>/<frontend>-<backend>-<at>s.png, with a contact sheet <out>/<scenario>.png and
<out>/index.md listing the jobs whose process ended before a picture was taken.
"""

import argparse
import concurrent.futures
import pathlib
import queue
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from typing import Any

import run
from frontends import BACKENDS, FRONTENDS, ROOT, Frontend

SOFTWARE = [name for name, how in BACKENDS.items() if how["display"] == "xvfb"]


def window_geometry(display: str, pid: int) -> tuple[int, ...] | None:
    """(x, y, width, height) of the biggest visible window of the process, or None."""
    env = {"DISPLAY": display, "PATH": "/usr/bin:/bin"}
    found = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    best = None
    for window in found.stdout.split():
        shown = subprocess.run(
            ["xdotool", "getwindowgeometry", "--shell", window],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        values = dict(line.split("=", 1) for line in shown.stdout.splitlines() if "=" in line)
        try:
            box = tuple(int(values[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))
        except (KeyError, ValueError):
            continue
        if box[2] > 1 and box[3] > 1 and (best is None or box[2] * box[3] > best[2] * best[3]):
            best = box
    return best


def capture(display: str, pid: int, target: Any) -> bool:
    box = window_geometry(display, pid) or (0, 0, 1600, 900)
    crop = f"{box[2]}x{box[3]}+{box[0]}+{box[1]}"
    done = subprocess.run(
        ["magick", "import", "-display", display, "-window", "root", "-crop", crop, "+repage", str(target)],
        capture_output=True,
        text=True,
        check=False,
    )
    return done.returncode == 0


def job(frontend: Any, backend: str, scenario: str, moments: Any, display: str, out: Path) -> tuple[Any, ...]:
    """Runs one job and returns (scenario, label, pictures, problem)."""
    label = f"{frontend.name}-{backend}"
    folder = out / scenario
    log = folder / f"{label}.log"
    scratch = ROOT / "tmp/benchmark/raw" / f"screen-{label}-{scenario}.json"
    command = frontend.command(scenario, backend, max(moments) + 2, scratch)
    with log.open("w") as stderr:
        process = subprocess.Popen(
            command, env=run.environment(frontend, backend, display), cwd=ROOT, stdout=subprocess.DEVNULL, stderr=stderr
        )
    started = time.monotonic()
    pictures, problem = [], ""
    try:
        for moment in moments:
            time.sleep(max(0.0, started + moment - time.monotonic()))
            if process.poll() is not None:
                problem = f"exited with {process.returncode} before {moment:g} s"
                break
            target = folder / f"{label}-{moment:g}s.png"
            if capture(display, process.pid, target):
                pictures.append(target)
            else:
                problem = f"no picture at {moment:g} s"
    finally:
        process.kill()
        process.wait()
    if problem:
        tail = [line for line in log.read_text(errors="replace").splitlines() if line.strip()][-1:]
        problem += f": {tail[0][:200]}" if tail else ""
    elif log.stat().st_size == 0:
        log.unlink()
    return scenario, label, pictures, problem


def build_frontend(name: str) -> bool:
    print(f"== build {name}", flush=True)
    if run.sh(FRONTENDS[name].build_command()).returncode != 0:
        print(f"   build failed, {name} left out", flush=True)
        return False
    return True


def make_contact_sheet(out: pathlib.Path, scenario: str, entries: list, moments: int) -> None:
    labelled = [
        part
        for label, pictures, _ in sorted(entries)
        for picture in pictures
        for part in ("-label", picture.stem, str(picture))
    ]
    if not labelled:
        return
    subprocess.run(
        [
            "montage",
            *labelled,
            "-tile",
            f"{moments * 2}x",
            "-geometry",
            "480x270+4+4",
            "-background",
            "#444",
            "-fill",
            "white",
            str(out / f"{scenario}.png"),
        ],
        check=False,
    )


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scenario", action="append", default=[])
    parser.add_argument("--frontend", action="append", default=[])
    parser.add_argument("--backend", action="append", default=[])
    parser.add_argument("--at", action="append", type=float, default=[])
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--out", default=str(ROOT / "tmp/benchmarks_screens"))
    return parser.parse_args()


def check_inputs(names: list[str], backends: list[str]) -> None:
    for tool in ("Xvfb", "xdotool", "magick", "montage"):
        if shutil.which(tool) is None:
            sys.exit(f"{tool} not found: run `just setup`")
    unknown = [n for n in names if n not in FRONTENDS] + [b for b in backends if b not in BACKENDS]
    if unknown:
        sys.exit(f"unknown: {', '.join(unknown)}")


def main() -> int:
    args = parse_arguments()
    names = args.frontend or list(FRONTENDS)
    backends = args.backend or SOFTWARE
    check_inputs(names, backends)
    moments = sorted(args.at or [0.5, 2.0])
    built = [name for name in names if args.no_build or build_frontend(name)]
    work = [
        (FRONTENDS[name], backend, scenario)
        for name in built
        for backend in backends
        if backend not in FRONTENDS[name].no_backends
        for scenario in FRONTENDS[name].scenarios + FRONTENDS[name].extra_scenarios
        if not args.scenario or scenario in args.scenario
    ]
    out = pathlib.Path(args.out)
    if out.exists():
        shutil.rmtree(out)
    for scenario in {scenario for _, _, scenario in work}:
        (out / scenario).mkdir(parents=True, exist_ok=True)
    (ROOT / "tmp/benchmark/raw").mkdir(parents=True, exist_ok=True)
    servers = [run.start_xvfb() for _ in range(max(1, args.jobs))]
    displays = queue.Queue()
    for _, display in servers:
        displays.put(display)

    def on_free_display(item: tuple[Frontend, str, str]) -> tuple:
        display = displays.get()
        try:
            return job(*item, moments, display, out)
        finally:
            displays.put(display)

    results = {}
    try:
        with concurrent.futures.ThreadPoolExecutor(len(servers)) as pool:
            for index, (scenario, label, pictures, problem) in enumerate(pool.map(on_free_display, work), 1):
                print(f"[{index}/{len(work)}] {scenario} / {label}: {problem or 'ok'}", flush=True)
                results.setdefault(scenario, []).append((label, pictures, problem))
    finally:
        for process, _ in servers:
            process.kill()
            process.wait()
    index = ["| scenario | job | problem |", "| --- | --- | --- |"]
    for scenario in sorted(results):
        make_contact_sheet(out, scenario, results[scenario], len(moments))
        index += [f"| {scenario} | {label} | {problem} |" for label, _, problem in sorted(results[scenario]) if problem]
    out.mkdir(parents=True, exist_ok=True)
    (out / "index.md").write_text("\n".join(index) + "\n")
    print(f"written to {out}: a folder and a contact sheet per scenario, problems in index.md")
    return 0


if __name__ == "__main__":
    sys.exit(main())
