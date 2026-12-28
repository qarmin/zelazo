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


class Driver:
    def __init__(self, call: Any, work: str) -> None:
        self.call = call
        self.work = work
        self.scale = 1.0
        self.window_id = ""

    def rect(self, key: str) -> dict:
        return live.node(self.call, key)["rect"]

    def settled(self) -> dict:
        return live.settled(self.call, 0.4)

    def screen_matches(self, step: str) -> tuple[int, float]:
        counters = self.settled()
        width, height = counters["width"], counters["height"]
        png = str(Path(self.work, f"reference-{step}.png"))
        with Path(png).open("wb") as file:
            file.write(base64.b64decode(self.call("screenshot")["data_base64"]))
        reference = subprocess.run(["convert", png, "-depth", "8", "rgb:-"], check=True, capture_output=True).stdout
        shown = subprocess.run(
            ["import", "-window", "root", "-crop", f"{width}x{height}+0+0", "-depth", "8", "rgb:-"],
            check=True,
            capture_output=True,
        ).stdout
        deltas = [abs(a - b) for a, b in zip(shown, reference, strict=False)]
        worst = max(deltas)
        share = (
            100.0 * sum(1 for i in range(0, len(deltas), 3) if max(deltas[i : i + 3]) > EDGE_DELTA) / (width * height)
        )
        exact = counters["renderer"] == "cpu"
        if (exact and worst > 0) or worst > MAX_WORST_DELTA or share > 1.0:
            subprocess.run(["import", "-window", "root", str(Path(self.work, f"shown-{step}.png"))], check=False)
            fail(f"{step}: the screen differs from the reference (worst {worst}, {share:.3f}%), see {self.work}")
        return worst, share

    def click(self, box: Any, dx: float = 8, dy: float = 8) -> None:
        subprocess.check_call(
            [
                "xdotool",
                "mousemove",
                "--window",
                self.window_id,
                str(int((box["x"] + dx) * self.scale)),
                str(int((box["y"] + dy) * self.scale)),
                "click",
                "1",
            ]
        )

    def at(self, box: Any, dx: float, dy: float) -> list[str]:
        return [str(int((box["x"] + dx) * self.scale)), str(int((box["y"] + dy) * self.scale))]

    def focus_window(self) -> None:
        wait(
            lambda: (
                self.call("window")["presented_frames"] > 0 and live.find_node(self.call, "pages-tab-0") is not None
            ),
            "the first frame",
        )
        self.scale = self.call("window")["scale"]
        self.window_id = subprocess.check_output(["xdotool", "search", "--name", TITLE], text=True).split()[0]
        subprocess.check_call(["xdotool", "windowfocus", self.window_id])

    def check_pages(self) -> None:
        for index, page in enumerate(PAGES):
            tab_key = f"pages-tab-{index}"
            self.click(self.rect(tab_key))
            wait(
                lambda tab_key=tab_key: any(
                    n["key"] == tab_key and n.get("state", {}).get("selected") for n in self.call("tree")["nodes"]
                ),
                f"the {page} tab",
            )
            diagnostics = self.call("diagnostics")
            if diagnostics:
                fail(f"{page}: {diagnostics}")
            worst, share = self.screen_matches(page.lower())
            print(f"ok     {page}: on screen as in the reference (worst {worst}, {share:.3f}% edge pixels), clean")

    def check_dock_drag(self) -> None:
        """A tab dragged by the real pointer onto the lower edge of the files group: the release is a drop."""
        call = self.call
        self.click(self.rect("pages-tab-5"))
        wait(lambda: live.find_node(call, "dock-tab-notes") is not None, "the dock page")
        notes, files = self.rect("dock-tab-notes"), self.rect("dock-group-0")
        subprocess.check_call(
            ["xdotool", "mousemove", "--window", self.window_id, *self.at(notes, 20, 10), "mousedown", "1"]
        )
        for step in range(1, 6):
            target = self.at(files, files["width"] / 2, files["height"] - 20 * step / 5 - (5 - step) * 40)
            subprocess.check_call(["xdotool", "mousemove", "--window", self.window_id, *target])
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
        worst, _share = self.screen_matches("dock-moved")
        print(f"ok     a tab dragged in the window lands in a new group (worst {worst})")

    def check_rubber_band(self) -> None:
        """A band dragged over the cells of the grid selects them, and held under the grid it scrolls it."""
        call = self.call
        self.click(self.rect("pages-tab-10"))
        wait(lambda: live.find_node(call, "photos-cell-10") is not None, "the grid page")
        first, last, grid = self.rect("photos-cell-1"), self.rect("photos-cell-10"), self.rect("photos")

        def selected() -> list[str]:
            nodes = call("tree")["nodes"]
            cells = (n for n in nodes if n["key"].startswith("photos-cell-"))
            return [n["key"].removeprefix("photos-cell-") for n in cells if n.get("state", {}).get("selected")]

        subprocess.check_call(
            ["xdotool", "mousemove", "--window", self.window_id, *self.at(first, 30, 30), "mousedown", "1"]
        )
        for part in (0.3, 0.6, 1.0):
            x = first["x"] + 30 + (last["x"] - first["x"]) * part
            y = first["y"] + 30 + (last["y"] - first["y"]) * part
            subprocess.check_call(
                ["xdotool", "mousemove", "--window", self.window_id, *self.at({"x": 0, "y": 0}, x, y)]
            )
            time.sleep(0.05)
        wait(lambda: selected() == ["1", "2", "9", "10"], "two by two cells under the band")
        worst, _share = self.screen_matches("rubber-band")
        below = self.at(grid, 150, grid["height"] + 20)
        subprocess.check_call(["xdotool", "mousemove", "--window", self.window_id, *below])
        wait(lambda: live.find_node(call, "photos-cell-1") is None, "the grid to scroll under a band held below it")
        subprocess.check_call(["xdotool", "mouseup", "1"])
        wait(lambda: live.find_node(call, "photos-band") is None, "the band to go with the button")
        print(f"ok     a rubber band selects cells and scrolls the grid at its edge (worst {worst})")

    def check_fade(self) -> None:
        call = self.call
        self.click(self.rect("pages-tab-0"))
        wait(lambda: live.find_node(call, "fruit-trigger") is not None, "the controls page")
        # The switch fades a note over 120 ms: the window shows several frames for it, then none.
        self.settled()
        before = call("window")["presented_frames"]
        self.click(self.rect("toggle"))
        time.sleep(0.6)
        during = call("window")["presented_frames"] - before
        quiet = call("window")["presented_frames"]
        time.sleep(0.5)
        after = call("window")["presented_frames"] - quiet
        if during < MIN_FRAMES_DURING or after != 0:
            fail(f"the fade showed {during} frames, then {after} more while idle")
        print(f"ok     the fade showed {during} frames, then the window went idle")

    def check_next_frame(self) -> None:
        call = self.call
        # Its first frame draws every glyph of the overlay, for which a slow machine needs longer than an answer waits.
        for overlay in (True, False):
            call("window", {"debug_overlay": overlay})
            self.settled()
        shown = self.settled()["presented_frames"]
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

    def check_primary_selection(self) -> None:
        """The amount selected by a double click, put into the name by the middle button."""
        self.click(self.rect("pages-tab-0"))
        wait(lambda: live.find_node(self.call, "amount-text") is not None, "the controls page")
        amount = self.rect("amount-text")
        aim = ["xdotool", "mousemove", "--window", self.window_id]
        subprocess.check_call([*aim, *self.at(amount, 3, 5), "click", "--repeat", "2", "--delay", "50", "1"])
        subprocess.check_call([*aim, *self.at(self.rect("name"), 14, 8), "click", "2"])
        wait(
            lambda: live.node(self.call, "name")["state"]["value"]["text"] == "12",
            "the selected amount in the name field",
        )
        print("ok     text selected in one field is pasted into another by the middle button")

    def check_dropdown(self) -> None:
        self.click(self.rect("fruit-trigger"))
        wait(lambda: live.find_node(self.call, "fruit-list") is not None, "the dropdown to open")
        worst, _share = self.screen_matches("dropdown")
        print(f"ok     the open dropdown is on screen over the content (worst {worst})")


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "gallery", ["--still"])
    try:
        driver = Driver(call, work)
        driver.focus_window()
        driver.check_pages()
        driver.check_dock_drag()
        driver.check_rubber_band()
        driver.check_fade()
        driver.check_next_frame()
        driver.check_primary_selection()
        driver.check_dropdown()
    finally:
        live.stop(process)
    print("gallery e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
