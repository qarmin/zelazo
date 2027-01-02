"""End-to-end check of live video in a real window: camera_wall runs under X (Xvfb in tools/test_window_xvfb.sh) with
simulated MJPEG cameras on their own threads. New frames must reach the screen without anybody touching the window,
as small damaged regions (the tiles), and the stream textures must follow the number of cameras shown.

usage: camera_wall_e2e.py CAMERA_WALL_BINARY WORK_DIR   (DISPLAY must point at an X server without a window manager)
"""

import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live
from live import fail, wait

EXPECTED_ARGC = 3

TITLE = "zelazo camera wall"
FPS = 20


def main(binary: str, work: str) -> None:
    process, call = live.launch(binary, work, "camera_wall", ["--res", "360", "--cameras", "4", "--fps", str(FPS)])
    try:

        def shown(count: int) -> bool:
            window = call("window")
            if window["presented_frames"] == 0:
                return False
            tiles = sum(1 for node in call("tree")["nodes"] if node["key"].startswith("tile-"))
            # Only the GPU renderer keeps a texture per stream; the CPU frame has the pixels themselves.
            return tiles == count and (window["renderer"] != "gpu" or window["textures"] == count)

        wait(lambda: shown(4), "four cameras on screen")
        start = call("window")
        if not start["keeps_awake"]:
            fail("the wall asks for the screen to stay on and it is not kept on")
        time.sleep(2.0)
        end = call("window")
        frames = end["presented_frames"] - start["presented_frames"]
        regions = end["uploaded_regions"] - start["uploaded_regions"]
        print(f"ok     {frames} frames in 2 s at {FPS} fps per camera, {regions} regions, renderer {end['renderer']}")
        if not FPS <= frames <= 4 * FPS * 2 + 10:
            fail(f"{frames} frames in 2 s: the streams do not drive the window as they should")
        if end["missing_media"] != 0:
            fail(f"{end['missing_media']} streams drawn as the placeholder")
        if end["renderer"] == "gpu":
            # The reference is drawn from the video frames the window drew, though the cameras have moved on since.
            reference = call("screenshot", {"source": "window"})["reference"]
            print(f"ok     the window's picture against the reference of its video frames: {reference}")
            if reference["visible_pixels"] != 0:
                fail(f"the window's picture is visibly not the reference: {reference}")
        stats = call("stats")
        if stats["damage"] not in ("regions", "none"):
            fail(f"a new video frame should damage its tile only, the last frame had {stats['damage']} damage")

        tree = call("tree")
        button = next(node for node in tree["nodes"] if node["key"] == "show-9")
        rect, scale = button["rect"], end["scale"]
        window_id = subprocess.check_output(["xdotool", "search", "--name", TITLE], text=True).split()[0]
        x, y = int((rect["x"] + rect["width"] / 2) * scale), int((rect["y"] + rect["height"] / 2) * scale)
        subprocess.check_call(["xdotool", "mousemove", "--window", window_id, str(x), str(y), "click", "1"])
        wait(lambda: shown(9), "nine cameras after the click")
        print("ok     the click shows nine cameras")
    finally:
        live.stop(process)
    print("camera wall e2e passed")


if __name__ == "__main__":
    if len(sys.argv) != EXPECTED_ARGC:
        fail(__doc__)
    main(sys.argv[1], sys.argv[2])
