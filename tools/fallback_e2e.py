"""End-to-end check of a window whose renderer fails while the application runs: the editor example under X (Xvfb in
tools/test_window_xvfb.sh), broken on purpose with ZELAZO_FAIL_FRAME. The application must go on with its state, the
next renderer must take the window over, the screen must be the reference frame again and the diagnostics must say so.

usage: fallback_e2e.py EDITOR_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import os
import sys
from pathlib import Path
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
from live import fail
from window_e2e import Window

CODE = "W-RENDER-006"


class Case(NamedTuple):
    renderer: str
    """`ZELAZO_RENDERER`; empty for what the application gets by itself."""
    fail_frame: str
    thread: str
    replaced: int
    """How many renderers fail before the window is drawn for good."""
    drawn_by: str


CASES = [
    Case("", "4", "1", 1, "OpenGL"),
    Case("", "4", "0", 1, "OpenGL"),
    Case("", "3,2", "1", 2, "softbuffer"),
    Case("", "1,1", "0", 2, "softbuffer"),
    Case("glow", "1", "1", 1, "softbuffer"),
    Case("cpu-gl", "4", "1", 1, "softbuffer"),
]


def check(case: Case, binary: str, work: str) -> None:
    os.environ["ZELAZO_RENDERER"] = case.renderer
    os.environ["ZELAZO_FAIL_FRAME"] = case.fail_frame
    os.environ["ZELAZO_RENDER_THREAD"] = case.thread
    name = f"{case.renderer or 'auto'} failing on {case.fail_frame}, render thread {case.thread}"
    window = Window(binary, work)
    try:
        window.wait(lambda: window.call("window")["presented_frames"] > 0, f"{name}: the window")
        window.xdo("mousemove", "5", "5")
        window.click("editor")
        window.xdo("type", "--delay", "40", "still")
        window.xdo("key", "Return")
        window.xdo("type", "--delay", "40", "here")
        window.wait(
            lambda: window.call("window")["replaced_renderers"] == case.replaced, f"{name}: {case.replaced} failures"
        )
        window.wait(lambda: "2 lines" in (window.text("status") or ""), f"{name}: the typed text")
        counters = window.assert_shows_reference("fallback")
        if case.drawn_by not in counters["backend"]:
            fail(f"{name}: drawn by {counters['backend']}, expected {case.drawn_by}")
        told = [found for found in window.call("diagnostics") if found["code"] == CODE]
        if len(told) != case.replaced:
            fail(f"{name}: {len(told)} diagnostics {CODE}, expected {case.replaced}")
        if window.process.poll() is not None:
            fail(f"{name}: the application ended")
        print(f"ok     {name}: now {counters['backend']}")
    finally:
        window.close()


def main(binary: str, work: str) -> None:
    Path(work).mkdir(parents=True, exist_ok=True)
    for case in CASES:
        check(case, binary, work)
    print(f"fallback OK: {len(CASES)} windows outlived their renderers")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
