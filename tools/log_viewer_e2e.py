"""End-to-end check of a live log in a real window: log_viewer runs under X (Xvfb in tools/test_window_xvfb.sh) with a
made-up service. Lines must keep arriving with nobody touching the window, following must keep the newest line on
screen, and typing into the filter through X must narrow the lines. A second window (the counts) opens from a button, its
counts follow the log, a click through X lands in it, and its Close button closes the X window. At last the user points
at a button for the control client.

usage: log_viewer_e2e.py LOG_VIEWER_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import json
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live
from live import fail, wait

MIN_LINES_ON_SCREEN = 10
MIN_SHOWN_FRAMES = 3
EXPECTED_WINDOWS = 2
EXPECTED_ARGC = 3

TITLE = "zelazo log"
COUNTS_TITLE = "zelazo log counts"


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "log_viewer", ["--rate", "50"])
    try:

        def on_screen() -> list:
            nodes = call("tree")["nodes"]
            box = next(n for n in nodes if n["key"] == "log")["rect"]
            lines = [
                n
                for n in nodes
                if n["key"].startswith("line-")
                and n.get("text")
                and box["y"] <= n["rect"]["y"]
                and n["rect"]["y"] + n["rect"]["height"] <= box["y"] + box["height"] + 1
            ]
            return sorted(lines, key=lambda n: n["rect"]["y"])

        def number(line: Any) -> int:
            return int(line["text"].split("#")[1].split()[0])

        wait(lambda: len(on_screen()) > MIN_LINES_ON_SCREEN, "the first lines")
        frames = call("window")["presented_frames"]
        first = number(on_screen()[-1])
        time.sleep(1.0)
        later = number(on_screen()[-1])
        shown = call("window")["presented_frames"] - frames
        if later <= first or shown < MIN_SHOWN_FRAMES:
            fail(f"nothing arrived on its own: last line #{first} then #{later}, {shown} frames")
        print(f"ok     lines arrive on their own and the newest is on screen (#{first} -> #{later}, {shown} frames)")

        window_id = subprocess.check_output(["xdotool", "search", "--name", f"^{TITLE}$"], text=True).split()[0]
        subprocess.check_call(["xdotool", "windowfocus", window_id])
        box = next(n for n in call("tree")["nodes"] if n["key"] == "filter")["rect"]
        scale = call("window")["scale"]
        x, y = int((box["x"] + 20) * scale), int((box["y"] + box["height"] / 2) * scale)
        subprocess.check_call(["xdotool", "mousemove", "--window", window_id, str(x), str(y), "click", "1"])
        subprocess.check_call(["xdotool", "type", "--delay", "30", "upload"])
        wait(lambda: on_screen() and all("upload" in n["text"] for n in on_screen()), "the filter to narrow the lines")
        print("ok     typing into the filter narrows the lines to 'upload'")

        check_second_window(process, call, work, scale)
        check_pick(process, call, work, window_id, scale)
    finally:
        live.stop(process)
    print("log viewer e2e passed")


def check_second_window(process: subprocess.Popen[bytes], call: live.Call, work: str, scale: float) -> None:
    def counts_window() -> list[str]:
        found = subprocess.run(
            ["xdotool", "search", "--name", f"^{COUNTS_TITLE}$"], capture_output=True, text=True, check=False
        )
        return found.stdout.split()

    call("input", {"action": "click", "target": {"key": "counts"}})
    wait(lambda: len(call("hello").get("windows", [])) == EXPECTED_WINDOWS, "the counts window in hello")
    wait(counts_window, "the counts window on the X server")

    def total() -> int:
        nodes = call("tree", {"window": 1})["nodes"]
        return sum(int(n["text"].split(": ")[1]) for n in nodes if n["key"].startswith("count-") and n.get("text"))

    before = total()
    wait(lambda: total() > before, "the counts to follow the log")
    print(f"ok     a second window opens and its counts follow the log ({before} -> {total()} lines)")

    own, main_window = call("window", {"window": 1}), call("window")
    if own["width"] == main_window["width"] or own["presented_frames"] == 0:
        fail(f"`window` about the second window answered with the main one's numbers: {own}")
    print(
        f"ok     `window` about the second window gives its own size and frames ({own['width']}x{own['height']}, "
        f"{own['presented_frames']} frames)"
    )
    check_batch(process, work, own)

    box = next(n for n in call("tree", {"window": 1})["nodes"] if n["key"] == "close-counts")["rect"]
    x, y = int((box["x"] + box["width"] / 2) * scale), int((box["y"] + box["height"] / 2) * scale)
    subprocess.check_call(["xdotool", "mousemove", "--window", counts_window()[0], str(x), str(y), "click", "1"])
    wait(lambda: not counts_window(), "a click on Close in the second window to close it")
    if call("hello").get("windows"):
        fail("the closed window is still listed by hello")
    print("ok     a click through X in the second window closes it")


def check_batch(process: subprocess.Popen[bytes], work: str, own: dict[str, Any]) -> None:
    """Each request of a batch is about its own window: its counters, and the pixels its own renderer drew."""
    batch = [
        {"jsonrpc": "2.0", "id": 1, "method": "window", "params": {"window": 1}},
        {"jsonrpc": "2.0", "id": 2, "method": "screenshot", "params": {"window": 1, "source": "window"}},
        {"jsonrpc": "2.0", "id": 3, "method": "screenshot", "params": {"source": "window"}},
    ]
    with live.connect(work, "log_viewer", process, Path(work, "log_viewer.log")) as asking:
        asking.sendall((json.dumps(batch) + "\n").encode())
        answers = json.loads(asking.makefile("r", encoding="utf-8").readline())
    failed = [answer["error"] for answer in answers if "error" in answer]
    if failed:
        fail(f"a batch about two windows: {failed}")
    counters, second, main_window = (answer["result"] for answer in answers)
    size = (own["width"], own["height"])
    if (counters["width"], counters["height"]) != size or (second["width"], second["height"]) != size:
        fail(f"a batch about the second window got {second['width']}x{second['height']} pixels, not {size}")
    if main_window["width"] == second["width"]:
        fail("a batch got the picture of one window for both")
    print("ok     a batch gets the counters and the pixels of the window each of its requests names")


def check_pick(process: subprocess.Popen[bytes], call: live.Call, work: str, window_id: str, scale: float) -> None:
    """A request to point at a node waits on a connection of its own; the click that answers it is not the
    application's."""
    asking = live.connect(work, "log_viewer", process, Path(work, "log_viewer.log"))
    asking.sendall(b'{"jsonrpc":"2.0","id":1,"method":"window","params":{"pick":true}}\n')
    wait(lambda: call("window")["picking"], "the window to wait for a node")
    box = live.node(call, "counts")["rect"]
    x, y = int((box["x"] + box["width"] / 2) * scale), int((box["y"] + box["height"] / 2) * scale)
    subprocess.check_call(["xdotool", "mousemove", "--window", window_id, str(x), str(y), "click", "1"])
    picked = json.loads(asking.makefile("r", encoding="utf-8").readline())["result"]["picked"]
    if picked["control"] != "counts" or call("hello").get("windows"):
        fail(f"the click named {picked['control']} or opened the window of the button")
    print("ok     the user points at a button and the waiting request gets its key")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
