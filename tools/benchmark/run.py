"""Runs frontends x backends x scenarios and appends one CSV row per run to benchmarks/results/<host>.csv (not committed: the readable result is docs/results/DIFFERENCES_PERFORMANCE.md).
Rows are collected in tmp/benchmark/pending/ and reach the results only when the whole run finishes, so an interrupted
or crashed run leaves the CSV untouched.

usage: run.py [--frontend NAME]... [--backend ID]... [--scenario NAME]... [--seconds S] [--repeat N] [--no-build]
              [--extra] [--out FILE] [--list]
Quick by default (2 s a run, one repeat, one Xvfb per backend, zelazo one process per scenario).
Software backends run on a private Xvfb; `vulkan` and `gl` run on the display you are on (real GPU: the window must be
visible and the mouse untouched). A frontend that cannot do something, or ignores the requested graphics API, gets a
row with that status instead of a number.
"""

import argparse
import csv
import datetime as dt
import os
import pathlib
import platform
import resource
import secrets
import shutil
import signal
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from subprocess import CompletedProcess, Popen

from frontends import Frontend

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from typing import Any

from frontends import BACKENDS, FRONTENDS, ROOT, honors

EXIT_UNSUPPORTED_BACKEND = 3
MIN_LIVE_FPS = 10
SECONDS_PER_MINUTE = 60
MINUTES_PER_HOUR = 60
MIN_FRAMES = 2

FIELDS = [
    "date",
    "commit",
    "machine",
    "frontend",
    "version",
    "backend",
    "scenario",
    "repeat",
    "status",
    "fps",
    "frames",
    "paint_median_ms",
    "paint_worst_ms",
    "paint_p95_ms",
    "paint_p99_ms",
    "interval_p50_ms",
    "interval_p95_ms",
    "interval_max_ms",
    "cpu_percent",
    "cpu_secs",
    "threads",
    "rss_mib",
    "wall_s",
    "graphics",
    "streams",
    "note",
]
LVP = next((str(p) for p in pathlib.Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json")), "")


def sh(command: list[str]) -> CompletedProcess[str]:
    return subprocess.run(command, capture_output=True, text=True, cwd=ROOT, check=False)


def machine() -> str:
    cpu = next(
        (
            line.split(":", 1)[1].strip()
            for line in Path("/proc/cpuinfo").read_text().splitlines()
            if line.startswith("model name")
        ),
        "?",
    )
    gpu = sh(["bash", "-c", "lspci 2>/dev/null | grep -iE 'vga|3d' | head -1 | cut -d: -f3-"]).stdout.strip()
    return f"{cpu}; {os.cpu_count()} threads; {platform.release()}; gpu: {gpu or 'none seen'}"


def migrate(path: Path) -> None:
    """An older result file has fewer columns: rewrite it with the current ones, so new rows line up under the header."""
    if not path.exists():
        return
    with path.open(newline="") as handle:
        reader = csv.DictReader(handle)
        if reader.fieldnames == FIELDS:
            return
        rows = list(reader)
    with path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, FIELDS, lineterminator="\n")
        writer.writeheader()
        writer.writerows({key: row.get(key, "") for key in FIELDS} for row in rows)


def start_xvfb() -> tuple[Popen[bytes], str]:
    number = 100 + secrets.randbelow(801)
    process = subprocess.Popen(
        ["Xvfb", f":{number}", "-screen", "0", "1920x1200x24", "-nolisten", "tcp"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(0.5)
    return process, f":{number}"


def environment(frontend: Any, backend: str, display: str) -> dict[str, str]:
    env = dict(os.environ)
    if display:
        env.pop("WAYLAND_DISPLAY", None)
        env["DISPLAY"] = display
    env.update({key: (LVP if value == "@lvp" else value) for key, value in BACKENDS[backend]["env"].items()})
    for key, value in frontend.env(backend).items():
        if value is None:
            env.pop(key, None)
        else:
            env[key] = value
    return env


def execute(command: list[str], env: dict[str, str], limit: Any) -> tuple[Any, ...] | None:
    """(returncode, stdout, last stderr line, wall seconds, cpu percent of one core, peak RSS in MiB or None), or None
    on timeout. CPU and peak RSS are of the whole process (exec to exit, GNU time), the same for every frontend."""
    before = sum(resource.getrusage(resource.RUSAGE_CHILDREN)[:2])
    started = time.time()
    timed = pathlib.Path("/usr/bin/time").exists()
    process = subprocess.Popen(
        ["/usr/bin/time", "-f", "MAXRSS_KB %M", *command] if timed else command,
        env=env,
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    )
    try:
        stdout, stderr = process.communicate(timeout=limit)
    except subprocess.TimeoutExpired:
        # The whole group: killing only GNU time leaves the frontend running, holding the pipes open forever.
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate()
        return None
    except KeyboardInterrupt:
        # Its own session does not hear the terminal's Ctrl-C.
        os.killpg(process.pid, signal.SIGKILL)
        raise
    wall = time.time() - started
    cpu = sum(resource.getrusage(resource.RUSAGE_CHILDREN)[:2]) - before
    lines = stderr.strip().splitlines()
    peak = None
    if timed and lines and lines[-1].startswith("MAXRSS_KB "):
        peak = int(lines.pop().split()[1]) / 1024
    return process.returncode, stdout, (lines or ["?"])[-1][:200], wall, 100 * cpu / wall, peak


def judge(frontend_row: Any, backend: str) -> dict[str, Any]:
    if frontend_row.get("status", "ok") == "ok" and not honors(backend, frontend_row.get("graphics", "")):
        frontend_row.update(
            status="ignored-backend", note=f"asked for {backend}, it used: {frontend_row['graphics']}"[:200]
        )
    return frontend_row


# batch: zelazo's scenarios in one process, quicker, but the state a scenario leaves (caches, heap) skews the next
SETTINGS = {"batch": False}


def run_frontend(
    frontend: Frontend,
    backend: str,
    scenarios: list[str],
    seconds: float,
    display: str,
    scratch: Path,
    announce: Callable[..., Any],
) -> Any:
    """Yields (scenario, row) for one frontend on one backend; `announce(scenario)` is called before each run."""
    env = environment(frontend, backend, display)
    if frontend.kind == "zelazo" and SETTINGS["batch"]:
        announce(f"batch of {len(scenarios)}")
        done = execute(frontend.batch_command(scenarios, seconds), env, (seconds + 3) * len(scenarios) + 120)
        if done is None:
            rows = {name: {"status": "timeout"} for name in scenarios}
        elif done[0] != 0:
            rows = {name: {"status": "failed", "note": done[2]} for name in scenarios}
        else:
            code, stdout, error, wall, cpu, peak = done
            parsed = frontend.parse_batch(stdout, scenarios)
            rows = {
                name: judge(
                    {
                        **parsed[name],
                        "status": "ok",
                        "wall_s": f"{wall:.1f}",
                        "cpu_percent": f"{cpu:.1f}",
                        "rss_mib": f"{peak or 0:.0f}",
                        "note": "cpu_percent is of the whole batch",
                    },
                    backend,
                )
                if name in parsed
                else {"status": "failed", "note": "no result line"}
                for name in scenarios
            }
        yield from rows.items()
        return
    for name in scenarios:
        announce(name)
        result = {}
        out = scratch / f"{frontend.name}-{backend}-{name}.json"
        try:
            done = execute(frontend.command(name, backend, seconds, out), env, seconds * 3 + 30)
            if done is None:
                result = {"status": "timeout"}
            else:
                code, stdout, error, wall, cpu, peak = done
                if code == EXIT_UNSUPPORTED_BACKEND:
                    result = {"status": "unsupported", "note": "the frontend has no such backend"}
                elif code != 0:
                    result = {"status": "failed", "note": error}
                else:
                    row = (
                        frontend.parse_single(stdout, name)
                        if frontend.kind == "zelazo"
                        else frontend.parse(stdout, out, name)
                    )
                    row.update(cpu_percent=f"{cpu:.1f}", cpu_secs=f"{cpu * wall / 100:.2f}")
                    if peak is not None:
                        row["rss_mib"] = f"{peak:.0f}"
                    result = judge({**row, "status": "ok", "wall_s": f"{wall:.1f}"}, backend)
        except Exception as problem:  # noqa: BLE001 - one broken adapter must not stop the matrix
            result = {"status": "failed", "note": f"{type(problem).__name__}: {problem}"[:200]}
        yield name, result


def presents(buildable: Any, backend: str, display: str, scratch: Path) -> None:
    """Stops the run when the real display does not show frames: an animated page must reach a few frames a second."""
    for name in buildable:
        frontend = FRONTENDS[name]
        if "ui_spot_100" in frontend.scenarios and backend not in frontend.no_backends:
            rows = dict(run_frontend(frontend, backend, ["ui_spot_100"], 2.0, display, scratch, lambda _label: None))
            fps = float(rows.get("ui_spot_100", {}).get("fps") or 0)
            if fps < MIN_LIVE_FPS:
                sys.exit(
                    f"{name} on {backend} reached {fps:g} fps on an animated page: the display is blanked or locked, "
                    "or the window is hidden. Wake it and keep it on, then run again."
                )
            return


def probe(buildable: Any, backends: Any, scratch: Path) -> tuple[Any, ...]:
    """Asks every frontend on every backend for a second of `idle` before the measuring starts, so that nothing is found
    unsupported or answered with another API halfway through. Returns (backends to measure by frontend, why a pair was
    left out, what a pair that stays draws with)."""
    pairs = {name: [] for name in buildable}
    refused, verified = {}, {}
    todo = [(name, backend) for backend in backends for name in buildable if backend not in FRONTENDS[name].no_backends]
    for backend in backends:
        xvfb, display = (None, "") if BACKENDS[backend]["display"] == "real" else start_xvfb()
        try:
            if BACKENDS[backend]["display"] == "real":
                presents(buildable, backend, display, scratch)
            for name in [n for n, b in todo if b == backend]:
                print(f"probe {name} / {backend} ... ", end="", flush=True)
                rows = dict(
                    run_frontend(FRONTENDS[name], backend, ["idle"], 1.5, display, scratch, lambda _label: None)
                )
                row = rows.get("idle", {})
                status = row.get("status", "failed")
                if status == "ok":
                    pairs[name].append(backend)
                    verified[(name, backend)] = (row.get("graphics") or "no adapter reported")[:110]
                    print("ok", flush=True)
                else:
                    why = {
                        "unsupported": "has no such backend",
                        "ignored-backend": row.get("note", "uses another API"),
                        "timeout": "did not answer in time",
                    }.get(status, row.get("note", status))
                    refused[(name, backend)] = why
                    print(f"left out: {why}", flush=True)
        finally:
            if xvfb:
                xvfb.kill()
                xvfb.wait()
    for name in buildable:
        for backend in backends:
            if backend in FRONTENDS[name].no_backends:
                refused[(name, backend)] = "has no such renderer"
    return pairs, refused, verified


def keep_display_awake() -> None:
    """A blanked or locked display presents no frames, and every run on it measures 0 fps: hold the idle inhibitor for the
    whole run by starting it again under one."""
    if os.environ.get("BENCH_INHIBITED") or not os.environ.get("DISPLAY"):
        return
    os.environ["BENCH_INHIBITED"] = "1"
    for tool in (
        ["gnome-session-inhibit", "--inhibit", "idle:suspend", "--reason", "zelazo benchmark"],
        ["systemd-inhibit", "--what=idle:sleep", "--why=zelazo benchmark"],
    ):
        # systemd-inhibit exists in a container too but fails there without a system bus.
        if shutil.which(tool[0]) and subprocess.run([*tool, "true"], capture_output=True, check=False).returncode == 0:
            os.execvp(tool[0], [*tool, sys.executable, "-I", *sys.argv])  # noqa: S606 - replacing this process is the point
    print("warning: no gnome-session-inhibit or systemd-inhibit, keep the screen on yourself", file=sys.stderr)


def clock(seconds: float) -> str:
    minutes = int(seconds // SECONDS_PER_MINUTE)
    return (
        f"{minutes // MINUTES_PER_HOUR} h {minutes % MINUTES_PER_HOUR:02} min"
        if minutes >= MINUTES_PER_HOUR
        else f"{minutes} min {int(seconds % SECONDS_PER_MINUTE):02} s"
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--frontend", action="append", default=[])
    parser.add_argument("--backend", action="append", default=[])
    parser.add_argument("--scenario", action="append", default=[])
    parser.add_argument("--seconds", type=float, default=2.0)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--no-probe", action="store_true", help="skip the check of what every frontend supports")
    parser.add_argument("--batch", action="store_true", help="run zelazo's scenarios in one process (quicker, skewed)")
    parser.add_argument("--extra", action="store_true", help="also the scenarios only some frontends have")
    parser.add_argument("--out", default=str(ROOT / "benchmarks/results" / f"{platform.node()}.csv"))
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    began = time.time()
    if not args.list:
        keep_display_awake()
    SETTINGS["batch"] = args.batch
    if args.list:
        for name, frontend in FRONTENDS.items():
            print(f"{name:8} {frontend.version:10} {' '.join(frontend.scenarios + frontend.extra_scenarios)}")
        print("backends:", ", ".join(f"{key} ({value['what']})" for key, value in BACKENDS.items()))
        return 0
    chosen = args.frontend or list(FRONTENDS)
    if not args.list and shutil.which("Xvfb") is None:
        print("Xvfb not found: run `just setup`", file=sys.stderr)
        return 2
    real = bool(os.environ.get("DISPLAY"))
    backends = args.backend or (
        ["cpu", "vulkan", "gl", "glow-es3", "glow-es2"]
        if real
        else ["cpu", "lavapipe", "gl-software", "glow-es3-software", "glow-es2-software"]
    )
    unknown = [name for name in chosen if name not in FRONTENDS] + [b for b in backends if b not in BACKENDS]
    if unknown:
        print("unknown:", ", ".join(unknown), file=sys.stderr)
        return 2
    out = pathlib.Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    scratch = ROOT / "tmp/benchmark/raw"
    scratch.mkdir(parents=True, exist_ok=True)
    commit = sh(["git", "rev-parse", "--short", "HEAD"]).stdout.strip()
    where = machine()
    migrate(out)
    pending = ROOT / "tmp/benchmark/pending" / f"{out.stem}-{dt.datetime.now().astimezone():%Y%m%d-%H%M%S}.csv"
    pending.parent.mkdir(parents=True, exist_ok=True)
    buildable = []
    why = {}
    for name in chosen:
        if args.no_build:
            buildable.append(name)
            continue
        print(f"== build {name}", flush=True)
        built = sh(FRONTENDS[name].build_command())
        if built.returncode == 0:
            buildable.append(name)
        else:
            lines = built.stderr.splitlines()
            why[name] = next(
                (line.strip() for line in lines if "fatal:" in line or "not found" in line),
                (lines or ["?"])[-1].strip(),
            )[:200]
            hint = " (run `just setup` for the system packages)" if "xkbcommon" in why[name] else ""
            print(f"   build failed: {why[name]}{hint}", file=sys.stderr)
    with pending.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, FIELDS, lineterminator="\n")
        writer.writeheader()

        def emit(name: str, backend: str, scenario: str, repeat: int, result: dict[str, str]) -> None:
            frontend = FRONTENDS[name]
            row = {
                "date": dt.datetime.now().astimezone().isoformat(timespec="seconds"),
                "commit": commit,
                "machine": where,
                "frontend": name,
                "version": frontend.version,
                "backend": backend,
                "scenario": scenario,
                "repeat": repeat,
                **result,
            }
            writer.writerow({key: row.get(key, "") for key in FIELDS})
            handle.flush()
            print(
                f"{row['status']:15} fps={row.get('fps', '')} cpu={row.get('cpu_percent', '')} {row.get('note', '')}",
                flush=True,
            )

        def wanted_for(name: str) -> list[str]:
            frontend = FRONTENDS[name]
            allowed = frontend.scenarios + (frontend.extra_scenarios if args.extra else [])
            return [s for s in (args.scenario or allowed) if s in frontend.scenarios + frontend.extra_scenarios]

        runnable = [b for b in backends if BACKENDS[b]["display"] != "real" or real]
        pairs = {name: [b for b in runnable if b not in FRONTENDS[name].no_backends] for name in buildable}
        built_at = time.time()
        refused = {}
        verified = {}
        if not args.no_probe:
            pairs, refused, verified = probe(buildable, runnable, scratch)
        total = args.repeat * sum(len(pairs[name]) * len(wanted_for(name)) for name in buildable)
        progress = {"done": 0, "started": time.time()}
        stalled = []
        per_run = args.seconds + 3
        print(f"\nPlan: {where}")
        print(
            f"display: {'DISPLAY=' + os.environ['DISPLAY'] if real else 'none (software backends only)'}; "
            f"{args.seconds:g} s a run, {args.repeat} repeat(s), a run costs about {per_run:g} s with start and exit"
        )
        print("backends:")
        for backend in backends:
            skipped = BACKENDS[backend]["display"] == "real" and not real
            where_it_runs = "your display" if BACKENDS[backend]["display"] == "real" else "private Xvfb"
            print(
                f"  {backend:12} {BACKENDS[backend]['what']} ({where_it_runs})"
                + ("  SKIPPED, no DISPLAY" if skipped else "")
            )
        print("frontends (scenarios | backends it will be measured on):")
        for name in chosen:
            if name in buildable:
                state = f"{len(wanted_for(name)):>3} scenarios | {' '.join(pairs[name]) or 'nothing'}"
            else:
                state = "build failed, not run"
            print(f"  {name:8} {FRONTENDS[name].version:10} {state}")
        if verified:
            print("what each pair draws with (checked before the runs):")
            for (name, backend), graphics in verified.items():
                print(f"  {name:8} {backend:12} {graphics}")
        if refused:
            print("left out (checked before the runs, not an error):")
            for (name, backend), reason in refused.items():
                print(f"  {name:8} {backend:12} {reason}")
        print(
            f"total {total} runs, {clock(total * (args.seconds + 0.8))} to {clock(total * per_run)} "
            "(less when a scenario times out and is skipped on the repeats)\n",
            flush=True,
        )

        def announce(label: str, backend: str, name: str, repeat: int) -> None:
            done = progress["done"]
            if done:
                left = (time.time() - progress["started"]) / done * (total - done)
                eta = f"  ~{int(left // 60)} min left"
            else:
                eta = ""
            print(f"[{done + 1}/{total}]{eta}  {name} / {backend} / {label} #{repeat} ... ", end="", flush=True)

        for name in chosen:
            if name not in buildable:
                for backend in [b for b in runnable if b not in FRONTENDS[name].no_backends]:
                    print(f"{name} / {backend} ... ", end="", flush=True)
                    emit(name, backend, "*", 1, {"status": "build-failed", "note": why.get(name, "")})
        for backend in backends:
            if not any(backend in pairs[name] for name in buildable):
                continue
            xvfb, display = (None, "") if BACKENDS[backend]["display"] == "real" else start_xvfb()
            try:
                if BACKENDS[backend]["display"] == "real" and not real:
                    continue
                for name in buildable:
                    if backend not in pairs[name]:
                        continue
                    frontend = FRONTENDS[name]
                    wanted = wanted_for(name)
                    failed = set()
                    for repeat in range(1, args.repeat + 1):
                        again = [s for s in wanted if s not in failed]
                        progress["done"] += len(wanted) - len(again)

                        def announce_here(
                            label: str, backend: str = backend, name: str = name, repeat: int = repeat
                        ) -> None:
                            announce(label, backend, name, repeat)

                        for scenario, result in run_frontend(
                            frontend, backend, again, args.seconds, display, scratch, announce_here
                        ):
                            emit(name, backend, scenario, repeat, result)
                            if (
                                scenario != "idle"
                                and result.get("status") == "ok"
                                and int(result.get("frames") or 0) < MIN_FRAMES
                            ):
                                stalled.append(f"{name} / {backend} / {scenario} #{repeat}")
                            if result.get("status") in ("timeout", "failed"):
                                failed.add(scenario)
                            progress["done"] += 1
            finally:
                if xvfb:
                    xvfb.kill()
                    xvfb.wait()
        if stalled:
            print(f"\n{len(stalled)} run(s) drew fewer than 2 frames, their numbers mean nothing:")
            for label in stalled:
                print(f"  {label}")
        ran = time.time() - progress["started"]
        mean = f", {ran / progress['done']:.1f} s a run" if progress["done"] else ""
        print(
            f"\ntook {clock(time.time() - began)}: build {clock(built_at - began)}, "
            f"probe {clock(progress['started'] - built_at)}, {progress['done']} runs {clock(ran)}{mean}"
        )
    publish(pending, out)
    print(f"rows appended to {out}")
    return 0


def publish(pending: Path, out: Path) -> None:
    rows = pending.read_text().splitlines(keepends=True)
    with out.open("a", newline="") as handle:
        handle.writelines(rows if not out.exists() or out.stat().st_size == 0 else rows[1:])
    pending.unlink()


def interrupted_main() -> int:
    try:
        return main()
    except KeyboardInterrupt:
        print(
            "\ninterrupted: nothing was written to benchmarks/results/, the partial rows stay in tmp/benchmark/pending/",
            file=sys.stderr,
        )
        return 130


if __name__ == "__main__":
    sys.exit(interrupted_main())
