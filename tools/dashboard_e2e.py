"""End-to-end check of a live dashboard in a real window: dashboard runs under X (Xvfb in tools/test_window_xvfb.sh)
reading this machine's /proc. Readings must keep arriving and reaching the screen with nobody touching the window.

usage: dashboard_e2e.py DASHBOARD_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live
from live import fail

MIN_READING_STEP = 3
MIN_SHOWN_FRAMES = 3
EXPECTED_ARGC = 3


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "dashboard", [])
    try:

        def readings() -> int:
            status = next(n for n in call("tree")["nodes"] if n["key"] == "status")
            return int(status["text"].split()[0])

        time.sleep(1.0)
        before, frames = readings(), call("window")["presented_frames"]
        time.sleep(2.0)
        after, shown = readings(), call("window")["presented_frames"] - frames
        if after - before < MIN_READING_STEP or shown < MIN_SHOWN_FRAMES:
            fail(f"readings {before} -> {after}, {shown} frames in 2 s")
        diagnostics = call("diagnostics")
        if diagnostics:
            fail(f"diagnostics: {diagnostics}")
        print(f"ok     {after - before} readings and {shown} frames in 2 s without input, no diagnostics")

        # The real pointer over the chart: the readout follows moves within the plot and goes when it leaves.
        def node(key: str) -> dict:
            return live.node(call, key)

        def wait(condition: Callable[..., Any], what: str) -> None:
            deadline = time.time() + 10
            while not condition():
                if time.time() > deadline:
                    fail(f"timed out waiting for {what}")
                time.sleep(0.05)

        scale = call("window")["scale"]
        window_id = subprocess.check_output(["xdotool", "search", "--name", "zelazo dashboard"], text=True).split()[0]
        plot = node("history-plot")["rect"]

        def move(fraction: float) -> None:
            x, y = plot["x"] + plot["width"] * fraction, plot["y"] + plot["height"] / 2
            subprocess.check_call(
                ["xdotool", "mousemove", "--window", window_id, str(int(x * scale)), str(int(y * scale))]
            )

        move(0.5)
        wait(lambda: live.find_node(call, "history-readout-text") is not None, "the readout under the pointer")
        first = node("history-readout-line")["rect"]["x"]
        move(0.25)
        wait(
            lambda: (
                (line := live.find_node(call, "history-readout-line")) is not None and line["rect"]["x"] < first - 50
            ),
            "the readout to follow a move within the plot",
        )
        subprocess.check_call(["xdotool", "mousemove", "--window", window_id, "5", "5"])
        wait(lambda: live.find_node(call, "history-readout-text") is None, "the readout to go with the pointer")
        print("ok     the chart's readout follows the real pointer within the plot and goes when it leaves")
    finally:
        live.stop(process)
    print("dashboard e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
