"""End-to-end check of the table in a real window: file_table runs under X (Xvfb in tools/test_window_xvfb.sh) with a
made-up listing of 200 000 files. xdotool drags a column grip, turns the wheel over the rows and presses keys; the
control socket checks the application state and the tree after each step.

usage: file_table_e2e.py FILE_TABLE_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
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
MAX_WORST_DELTA = 72
MAX_EDGE_SHARE_PERCENT = 0.5
ROW_KEY_DASHES = 2
EXPECTED_ARGC = 3

TITLE = "zelazo files"


def assert_screen_is_reference(call: Any, work: str, step: str) -> None:
    """The X screen against the reference CPU frame: exact for the CPU renderer, glyph edges aside for the GPU."""
    counters = live.settled(call, 0.4)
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
    if len(shown) != len(reference):
        fail(f"{step}: {len(shown)} bytes on screen, {len(reference)} in the reference")
    deltas = [abs(a - b) for a, b in zip(shown, reference, strict=False)]
    worst = max(deltas)
    share = 100.0 * sum(1 for i in range(0, len(deltas), 3) if max(deltas[i : i + 3]) > EDGE_DELTA) / (width * height)
    if worst > MAX_WORST_DELTA or share > MAX_EDGE_SHARE_PERCENT:
        subprocess.run(["import", "-window", "root", str(Path(work, f"shown-{step}.png"))], check=False)
        fail(f"{step}: the screen differs from the reference frame (worst {worst}, {share:.3f}% of pixels), see {work}")


class Driver:
    """The running application: the control socket plus xdotool on its window."""

    def __init__(self, call: Any, work: str) -> None:
        self.call = call
        self.work = work
        self.scale = call("window")["scale"]
        self.window_id = subprocess.check_output(["xdotool", "search", "--name", TITLE], text=True).split()[0]
        subprocess.check_call(["xdotool", "windowfocus", self.window_id])

    def node(self, key: str) -> dict:
        return live.node(self.call, key)

    def at(self, rect: Any) -> tuple[int, int]:
        return (
            int((rect["x"] + rect["width"] / 2) * self.scale),
            int((rect["y"] + rect["height"] / 2) * self.scale),
        )

    def xdo(self, *arguments: str) -> None:
        subprocess.check_call(["xdotool", *arguments])

    def click_at(self, x: int, y: int) -> None:
        self.xdo("mousemove", "--window", self.window_id, str(x), str(y), "click", "1")

    def drag_grip(self) -> None:
        size_before = self.node("files-head-size")["rect"]["x"]
        x, y = self.at(self.node("files-resize-name")["rect"])
        self.xdo("mousemove", "--window", self.window_id, str(x), str(y), "mousedown", "1")
        for step in range(1, 7):
            self.xdo("mousemove", "--window", self.window_id, str(x + step * 10), str(y))
            time.sleep(0.03)
        self.xdo("mouseup", "1")
        wait(lambda: self.node("files-head-size")["rect"]["x"] >= size_before + 59, "the column to widen by the drag")
        print("ok     dragging the grip widened the first column by 60 px")

    def wheel_with_selected_row(self) -> None:
        body = self.node("files-body")["rect"]
        self.click_at(*self.at(body))
        wait(
            lambda: any(
                n["key"].startswith("files-row-") and n.get("state", {}).get("selected")
                for n in self.call("tree")["nodes"]
            ),
            "a click to select a row",
        )
        self.xdo("click", "--repeat", "40", "--delay", "5", "5")
        wait(
            lambda: (self.node("files-body").get("scroll") or {}).get("offset_y", 0) > 0,
            "the wheel to scroll the rows",
        )
        assert_screen_is_reference(self.call, self.work, "wheel")
        # The reference frame comes from the same display list, so it cannot show missing rows: count them.
        top, bottom = body["y"], body["y"] + body["height"]
        shown = [
            n
            for n in self.call("tree")["nodes"]
            if n["key"].startswith("files-row-") and top - 26 < n["rect"]["y"] < bottom
        ]
        if len(shown) < int(body["height"] // 26):
            fail(f"after the wheel only {len(shown)} rows are on the visible part of the table")
        print("ok     with a row selected, the wheel scrolls the rows and the screen shows them")

    def selected_rows(self) -> list[int]:
        rows = (
            n
            for n in self.call("tree")["nodes"]
            if n["key"].startswith("files-row-") and n["key"].count("-") == ROW_KEY_DASHES
        )
        return [int(n["key"].rsplit("-", 1)[1]) for n in rows if n.get("state", {}).get("selected")]

    def drag_band(self) -> None:
        """A band over the rows selects those it touches, and held under the table it scrolls it."""
        x, y = self.at(self.node("files-row-1")["rect"])
        _, last = self.at(self.node("files-row-4")["rect"])
        self.xdo("mousemove", "--window", self.window_id, str(x), str(y), "mousedown", "1")
        for part in (0.3, 0.6, 1.0):
            self.xdo("mousemove", "--window", self.window_id, str(int(x - 80 * part)), str(int(y + (last - y) * part)))
            time.sleep(0.03)
        wait(lambda: self.selected_rows() == [1, 2, 3, 4], "four rows under the band")
        assert_screen_is_reference(self.call, self.work, "band")
        body = self.node("files-body")["rect"]
        below = int((body["y"] + body["height"] + 20) * self.scale)
        self.xdo("mousemove", "--window", self.window_id, str(x), str(below))
        wait(lambda: live.find_node(self.call, "files-row-1") is None, "the table to scroll under a band held below it")
        self.xdo("mouseup", "1")
        wait(lambda: live.find_node(self.call, "files-band") is None, "the band to go with the button")
        self.xdo("key", "Home")
        wait(lambda: self.selected_rows() == [0], "Home to select the first row alone")
        print("ok     a rubber band selects rows and scrolls the table at its edge")

    def select_folder_and_press_end(self) -> None:
        fx, fy = self.at(self.node("folders-row-2")["rect"])
        self.click_at(fx + 40, fy)
        wait(lambda: self.node("folders-row-2")["state"].get("selected"), "a click to select a folder")
        print(f"ok     the folder tree selects {self.node('folders-row-2-label')['text']!r}")

        self.click_at(*self.at(self.node("files-body")["rect"]))
        self.xdo("key", "End")

        def last_selected() -> bool:
            rows = [
                n
                for n in self.call("tree")["nodes"]
                if n["key"].startswith("files-row-") and n["key"].count("-") == ROW_KEY_DASHES
            ]
            if not rows:
                return False
            last = max(rows, key=lambda n: int(n["key"].rsplit("-", 1)[1]))
            return last.get("state", {}).get("selected", False)

        wait(last_selected, "End to select the last file of the folder")
        print("ok     End in the narrowed table works")


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "file_table", ["--synthetic", "200000"])
    try:
        wait(
            lambda: live.find_node(call, "files-row-0") is not None and call("window")["presented_frames"] > 0,
            "the listing",
        )
        driver = Driver(call, work)
        driver.drag_grip()
        driver.drag_band()
        driver.wheel_with_selected_row()
        driver.select_folder_and_press_end()
        if call("window")["missing_media"] != 0:
            fail("unexpected placeholders")
    finally:
        live.stop(process)
    print("file table e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
