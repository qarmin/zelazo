"""A picture of every frontend running the same scenario, side by side: are they showing the same thing?

usage: shots.py [--scenario S]... [--frontend F]... [--backend B] [--wait SECONDS]
For each scenario the frontends run on a private Xvfb (default backend lavapipe), a screenshot of the screen is taken
`--wait` seconds in, and benchmarks/shots/<scenario>/<frontend>.png plus a contact sheet benchmarks/shots/<scenario>.png
(ImageMagick `import` and `montage`) are written. Look at the sheet before trusting a comparison of the numbers.
"""

import argparse
import pathlib
import subprocess
import sys
import time
from typing import Any

from frontends import Frontend

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import run
from frontends import FRONTENDS, ROOT

DEFAULT = ["ui_spot_100", "cost_slider", "cost_textedit", "cost_combo", "card_spot_500"]


def shoot(frontend: Frontend, backend: str, scenario: str, display: str, wait: float, target: Any) -> bool:
    out = ROOT / "tmp/benchmark/raw" / f"shot-{frontend.name}-{scenario}.json"
    command = frontend.command(scenario, backend, wait + 4, out)
    process = subprocess.Popen(
        command,
        env=run.environment(frontend, backend, display),
        cwd=ROOT,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        time.sleep(wait)
        done = subprocess.run(
            [
                "magick",
                "import",
                "-display",
                display,
                "-window",
                "root",
                "-crop",
                "1600x900+0+0",
                "+repage",
                str(target),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        return done.returncode == 0
    finally:
        process.kill()
        process.wait()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scenario", action="append", default=[])
    parser.add_argument("--frontend", action="append", default=[])
    parser.add_argument("--backend", default="lavapipe")
    parser.add_argument("--wait", type=float, default=5.0)
    args = parser.parse_args()
    backend = args.backend
    names = [name for name in (args.frontend or list(FRONTENDS)) if backend not in FRONTENDS[name].no_backends]
    scenarios = args.scenario or DEFAULT
    root = ROOT / "benchmarks/shots"
    xvfb, display = run.start_xvfb()
    try:
        for scenario in scenarios:
            folder = root / scenario
            folder.mkdir(parents=True, exist_ok=True)
            made = []
            for name in names:
                frontend = FRONTENDS[name]
                if scenario not in frontend.scenarios + frontend.extra_scenarios:
                    continue
                target = folder / f"{name}.png"
                print(f"{scenario} / {name} ... ", end="", flush=True)
                ok = shoot(frontend, backend, scenario, display, args.wait, target)
                print("ok" if ok else "no picture", flush=True)
                if ok:
                    made.append((name, target))
            if made:
                labelled = [part for name, target in made for part in ("-label", name, str(target))]
                sheet = root / f"{scenario}.png"
                subprocess.run(
                    ["montage", *labelled, "-tile", "3x", "-geometry", "800x450+4+4", str(sheet)], check=False
                )
                print(f"  sheet: {sheet}")
    finally:
        xvfb.kill()
        xvfb.wait()
    return 0


if __name__ == "__main__":
    sys.exit(main())
