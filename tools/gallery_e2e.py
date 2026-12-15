"""End-to-end check of every widget in a real window: gallery runs under X (Xvfb in tools/test_window_xvfb.sh), xdotool
clicks through its tabs, and on every page the screen must match the reference frame (exactly with the CPU renderer,
within glyph-edge tolerance with the GPU) with no diagnostics. Also opens the dropdown to see a popup on screen.

usage: gallery_e2e.py GALLERY_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import base64
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live
from live import fail, wait

EDGE_DELTA = 24
MAX_WORST_DELTA = 96
MIN_FRAMES_DURING = 4
MAX_FRAME_WAIT_SECONDS = 0.2
EXPECTED_ARGC = 3

TITLE = "zelazo gallery"
PAGES = ["Controls", "Pickers", "Data", "Chart", "Layout", "Dock", "Shapes"]


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "gallery", [])
    try:

        def rect(key: str) -> dict:
            return live.node(call, key)["rect"]

        def settled() -> dict:
            return live.settled(call, 0.4)

        def screen_matches(step: str) -> tuple[int, float]:
            counters = settled()
            width, height = counters["width"], counters["height"]
            png = str(Path(work, f"reference-{step}.png"))
            with Path(png).open("wb") as file:
                file.write(base64.b64decode(call("screenshot")["data_base64"]))
            reference = subprocess.run(["convert", png, "-depth", "8", "rgb:-"], check=True, capture_output=True).stdout
            shown = subprocess.run(
                ["import", "-window", "root", "-crop", f"{width}x{height}+0+0", "-depth", "8", "rgb:-"],
                check=True,
                capture_output=True,
            ).stdout
            deltas = [abs(a - b) for a, b in zip(shown, reference, strict=False)]
            worst = max(deltas)
            share = (
                100.0
                * sum(1 for i in range(0, len(deltas), 3) if max(deltas[i : i + 3]) > EDGE_DELTA)
                / (width * height)
            )
            exact = counters["renderer"] == "cpu"
            if (exact and worst > 0) or worst > MAX_WORST_DELTA or share > 1.0:
                subprocess.run(["import", "-window", "root", str(Path(work, f"shown-{step}.png"))], check=False)
                fail(f"{step}: the screen differs from the reference (worst {worst}, {share:.3f}%), see {work}")
            return worst, share

        wait(
            lambda: call("window")["presented_frames"] > 0 and live.find_node(call, "pages-tab-0") is not None,
            "the first frame",
        )
        scale = call("window")["scale"]
        window_id = subprocess.check_output(["xdotool", "search", "--name", TITLE], text=True).split()[0]
        subprocess.check_call(["xdotool", "windowfocus", window_id])

        def click(box: Any, dx: float = 8, dy: float = 8) -> None:
            subprocess.check_call(
                [
                    "xdotool",
                    "mousemove",
                    "--window",
                    window_id,
                    str(int((box["x"] + dx) * scale)),
                    str(int((box["y"] + dy) * scale)),
                    "click",
                    "1",
                ]
            )

        for index, page in enumerate(PAGES):
            click(rect(f"pages-tab-{index}"))
            tab_key = f"pages-tab-{index}"
            wait(
                lambda tab_key=tab_key: any(
                    n["key"] == tab_key and n.get("state", {}).get("selected") for n in call("tree")["nodes"]
                ),
                f"the {page} tab",
            )
            diagnostics = call("diagnostics")
            if diagnostics:
                fail(f"{page}: {diagnostics}")
            worst, share = screen_matches(page.lower())
            print(f"ok     {page}: on screen as in the reference (worst {worst}, {share:.3f}% edge pixels), clean")

        # A tab dragged by the real pointer onto the lower edge of the files group: the release is a drop.
        def at(box: Any, dx: int, dy: int) -> list[str]:
            return [str(int((box["x"] + dx) * scale)), str(int((box["y"] + dy) * scale))]

        click(rect("pages-tab-5"))
        wait(lambda: live.find_node(call, "dock-tab-notes") is not None, "the dock page")
        notes, files = rect("dock-tab-notes"), rect("dock-group-0")
        subprocess.check_call(["xdotool", "mousemove", "--window", window_id, *at(notes, 20, 10), "mousedown", "1"])
        for step in range(1, 6):
            target = at(files, files["width"] / 2, files["height"] - 20 * step / 5 - (5 - step) * 40)
            subprocess.check_call(["xdotool", "mousemove", "--window", window_id, *target])
            time.sleep(0.05)
        wait(lambda: live.find_node(call, "dock-drop") is not None, "the drop preview while dragging")
        subprocess.check_call(["xdotool", "mouseup", "1"])
        wait(
            lambda: live.find_node(call, "dock-group-00") is not None and live.find_node(call, "dock-drop") is None,
            "the files group to split",
        )
        if not any(
            n["key"] == "dock-tab-notes" and n["rect"]["y"] > files["y"] + files["height"] / 3
            for n in call("tree")["nodes"]
        ):
            fail("the notes tab is not in the lower half of the left column")
        worst, share = screen_matches("dock-moved")
        print(f"ok     a tab dragged in the window lands in a new group (worst {worst})")

        click(rect("pages-tab-0"))
        wait(lambda: live.find_node(call, "fruit-trigger") is not None, "the controls page")
        # The switch fades a note over 120 ms: the window shows several frames for it, then none.
        settled()
        before = call("window")["presented_frames"]
        click(rect("toggle"))
        time.sleep(0.6)
        during = call("window")["presented_frames"] - before
        quiet = call("window")["presented_frames"]
        time.sleep(0.5)
        after = call("window")["presented_frames"] - quiet
        if during < MIN_FRAMES_DURING or after != 0:
            fail(f"the fade showed {during} frames, then {after} more while idle")
        print(f"ok     the fade showed {during} frames, then the window went idle")
        shown = settled()["presented_frames"]
        asked = time.time()
        if (
            call("window", {"next_frame": True})["presented_frames"] != shown
            or time.time() - asked > MAX_FRAME_WAIT_SECONDS
        ):
            fail("window with next_frame and no frame on its way did not answer at once")
        lit = call("window", {"debug_overlay": True, "next_frame": True})["presented_frames"]
        call("window", {"debug_overlay": False, "next_frame": True})
        if lit <= shown:
            fail(f"window with next_frame answered before the frame of the overlay ({lit} frames, {shown} before)")
        print("ok     window next_frame answers at once when idle and after the frame a request asks for")
        click(rect("fruit-trigger"))
        wait(lambda: live.find_node(call, "fruit-list") is not None, "the dropdown to open")
        worst, share = screen_matches("dropdown")
        print(f"ok     the open dropdown is on screen over the content (worst {worst})")
    finally:
        live.stop(process)
    print("gallery e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
