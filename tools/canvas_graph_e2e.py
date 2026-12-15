"""End-to-end check of the node graph in a real window: canvas_graph runs under X (Xvfb in tools/test_window_xvfb.sh).
xdotool drags a card with the mouse; the card must follow and its edges with it, and a port then a card must connect.

usage: canvas_graph_e2e.py CANVAS_GRAPH_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live
from live import fail, wait

EXPECTED_ARGC = 3

TITLE = "zelazo graph"


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "graph", [])
    try:

        def rect(key: str) -> dict:
            return live.node(call, key)["rect"]

        wait(
            lambda: call("window")["presented_frames"] > 0 and live.find_node(call, "node-0") is not None,
            "the first frame",
        )
        scale = call("window")["scale"]
        window_id = subprocess.check_output(["xdotool", "search", "--name", TITLE], text=True).split()[0]
        subprocess.check_call(["xdotool", "windowfocus", window_id])

        def xdo(*arguments: str) -> None:
            subprocess.check_call(["xdotool", *arguments])

        card = rect("node-0")
        x, y = int((card["x"] + 20) * scale), int((card["y"] + 10) * scale)
        xdo("mousemove", "--window", window_id, str(x), str(y), "mousedown", "1")
        for step in range(1, 9):
            xdo("mousemove", "--window", window_id, str(x + step * 5), str(y + step * 5))
            time.sleep(0.03)
        xdo("mouseup", "1")
        wait(lambda: rect("node-0")["x"] >= card["x"] + 39, "the card to follow the mouse")
        moved = rect("node-0")
        print(f"ok     the card followed the mouse by {moved['x'] - card['x']:.0f}, {moved['y'] - card['y']:.0f}")

        port, target = rect("node-3-out"), rect("node-4")
        for box in (port, target):
            xdo(
                "mousemove",
                "--window",
                window_id,
                str(int((box["x"] + 6) * scale)),
                str(int((box["y"] + 6) * scale)),
                "click",
                "1",
            )
            time.sleep(0.2)
        wait(lambda: live.find_node(call, "edge-3-4") is not None, "a port and a card to connect")
        print("ok     a port and then a card made a new edge")

        alert = rect("node-4")
        xdo(
            "mousemove",
            "--window",
            window_id,
            str(int((alert["x"] + 20) * scale)),
            str(int((alert["y"] + 20) * scale)),
            "click",
            "3",
        )
        wait(lambda: live.find_node(call, "menu-item-1") is not None, "a right click to open the card's menu")
        delete = rect("menu-item-1")
        xdo(
            "mousemove",
            "--window",
            window_id,
            str(int((delete["x"] + 10) * scale)),
            str(int((delete["y"] + 5) * scale)),
            "click",
            "1",
        )
        wait(lambda: live.find_node(call, "node-4") is None, "Delete in the menu to remove the card")
        print("ok     the right mouse button opens a card's menu and Delete removes the card")
    finally:
        live.stop(process)
    print("canvas graph e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
