"""Build times and binary sizes of every frontend: clean dev, dev after an edit, clean release, release after an edit.

usage: build_times.py [--frontend NAME]... [--out FILE]   (default: every frontend, appends to spikes/results/compile.tsv)
Every build goes to its own target directory under tmp/build_times/, so a running benchmark's binaries are never touched.
Run it with nothing else compiling: the numbers are wall time. An edit is a comment appended to the app's main.rs.
"""

import argparse
import datetime as dt
import os
import pathlib
import re
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from frontends import FRONTENDS  # noqa: E402

HEADER = [
    "toolkit",
    "date",
    "clean_dev_s",
    "dev_edit_s",
    "dev_edit2_s",
    "clean_release_s",
    "release_edit_s",
    "dev_bin_mb",
    "release_bin_mb",
    "packages",
]


def package_of(manifest: Path) -> str:
    match = re.search(r'^name\s*=\s*"([^"]+)"', manifest.read_text(), re.MULTILINE)
    if match is None:
        msg = f"{manifest} has no package name"
        raise ValueError(msg)
    return match.group(1)


def timed(command: list[str], env: dict[str, str], cwd: Path) -> float:
    started = time.time()
    done = subprocess.run(command, env=env, cwd=cwd, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise RuntimeError(" ".join(command) + ": " + (done.stderr.strip().splitlines() or ["?"])[-1])
    return time.time() - started


def measure(name: str) -> list[Any]:
    frontend = FRONTENDS[name]
    if frontend.kind == "zelazo":
        directory, package, binary = ROOT, "zelazo-example-benchmarks", "benchmarks"
        edited = ROOT / "examples/benchmarks/src/main.rs"
        cargo = ["cargo", "build", "-p", package]
        lock = ROOT / "Cargo.lock"
    else:
        directory = frontend.directory
        package = package_of(directory / "Cargo.toml")
        binary = frontend.bin_name or package
        edited = directory / "src/main.rs"
        cargo = ["cargo", "build"]
        lock = directory / "Cargo.lock"
    target = ROOT / "tmp/build_times" / name
    subprocess.run(["rm", "-rf", str(target)], check=True)
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    original = edited.read_text()
    release = [*cargo, "--release"]

    def edit_and_build(command: list[str]) -> float:
        edited.write_text(edited.read_text() + f"\n// build_times {time.time_ns()}\n")
        return timed(command, env, directory)

    try:
        clean_dev = timed(cargo, env, directory)
        dev_edit = edit_and_build(cargo)
        dev_edit2 = edit_and_build(cargo)
        clean_release = timed(release, env, directory)
        release_edit = edit_and_build(release)
    finally:
        edited.write_text(original)

    def size(profile: str) -> int:
        return round((target / profile / binary).stat().st_size / 1e6)

    packages = len(re.findall(r"^name = ", lock.read_text(), re.MULTILINE))
    return [
        name,
        dt.datetime.now().astimezone().date().isoformat(),
        f"{clean_dev:.1f}",
        f"{dev_edit:.1f}",
        f"{dev_edit2:.1f}",
        f"{clean_release:.1f}",
        f"{release_edit:.1f}",
        size("debug"),
        size("release"),
        packages,
    ]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--frontend", action="append", default=[])
    parser.add_argument("--out", default=str(ROOT / "spikes/results/compile.tsv"))
    args = parser.parse_args()
    names = args.frontend or [name for name, frontend in FRONTENDS.items() if not frontend.features]
    unknown = [name for name in names if name not in FRONTENDS]
    if unknown:
        print("unknown:", ", ".join(unknown), file=sys.stderr)
        return 2
    out = pathlib.Path(args.out)
    if not out.exists():
        out.write_text("\t".join(HEADER) + "\n")
    for index, name in enumerate(names, 1):
        print(f"[{index}/{len(names)}] {name}: clean dev, 2 edits, clean release, edit ...", flush=True)
        try:
            row = measure(name)
        except (RuntimeError, OSError) as problem:
            print(f"   failed: {problem}", file=sys.stderr)
            continue
        with out.open("a") as handle:
            handle.write("\t".join(str(cell) for cell in row) + "\n")
        print("   " + " ".join(str(cell) for cell in row[2:]), flush=True)
    print(f"rows appended to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
