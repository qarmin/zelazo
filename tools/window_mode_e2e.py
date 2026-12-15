"""End-to-end check of how a window opens: the editor example under X (Xvfb in tools/test_window_xvfb.sh) on a display
that reports two pixels per unit of layout. `--unscaled` must give the window exactly the pixels it asked for and lay
it out one to one; without it the same size is in units of layout. A window that is not resizable must still take the
size it asked for. Full screen needs a window manager, which this X server does not have: it is only checked not to
fail here (tools/mutter_e2e.py checks it under one).

usage: window_mode_e2e.py EDITOR_BINARY WORK_DIR   (DISPLAY must point at an X server, WINIT_X11_SCALE_FACTOR=2)
"""

import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from typing import Any

import live
from live import fail


def window_of(binary: str, work: str, name: str, args: list[str]) -> tuple[Any, ...]:
    process, call = live.launch(binary, work, name, args)
    try:
        while call("window")["presented_frames"] < 1:
            time.sleep(0.05)
        window = call("window")
        root = call("tree")["nodes"][0]["rect"]
        call("window", {"close": True})
        process.wait(timeout=10)
        return (window["width"], window["height"], window["scale"], root["width"], root["height"])
    finally:
        if process.poll() is None:
            process.kill()


def main(binary: str, work: str) -> None:
    Path(work).mkdir(parents=True, exist_ok=True)
    if os.environ.get("WINIT_X11_SCALE_FACTOR") != "2":
        fail("run with WINIT_X11_SCALE_FACTOR=2")
    cases = [
        ("scaled", ["--window", "400x300"], (800, 600, 2.0, 400, 300)),
        ("unscaled", ["--window", "400x300", "--unscaled"], (400, 300, 1.0, 400, 300)),
        ("borderless", ["--window", "400x300", "--unscaled", "--window-mode", "borderless"], (400, 300, 1.0, 400, 300)),
        ("fixed", ["--window", "400x300", "--window-mode", "fixed"], (800, 600, 2.0, 400, 300)),
    ]
    for name, args, expected in cases:
        got = window_of(binary, work, name, args)
        if got != expected:
            fail(f"{name}: pixels, scale and layout are {got}, expected {expected}")
    width, height, scale, _, _ = window_of(binary, work, "fullscreen", ["--window-mode", "fullscreen", "--unscaled"])
    if scale != 1.0 or width < 1 or height < 1:
        fail(f"fullscreen: {width}x{height} at scale {scale}")
    print(f"window modes OK: {len(cases)} sizes exact, full screen opened as {width}x{height}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
