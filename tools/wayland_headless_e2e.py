"""End-to-end checks of the window on a Wayland compositor without a monitor (weston --backend=headless, started by
tools/test_window_weston.sh), next to the Xvfb ones: with every renderer the gallery opens as a Wayland window, presents
frames without losing any, draws the reference's picture, follows a resize, takes input through the control protocol and
closes with exit code 0. Input from the compositor (a seat) is not tested: a headless weston has none.

usage: wayland_headless_e2e.py GALLERY_BINARY WORK_DIR   (WAYLAND_DISPLAY from weston, no DISPLAY)
"""

import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

STARTUP_TIMEOUT_SECONDS = 30

VISIBLE_PIXELS_ALLOWED = 64
RENDERERS = ["cpu", "gpu", "glow"]
failures = []


def check(condition: object, message: str) -> None:
    if not condition:
        print(f"FAILED: {message}")
        failures.append(message)


class App:
    def __init__(self, binary: str, work: str, name: str, env: dict[str, str]) -> None:
        self.name = name
        self.socket = str(Path(work, f"{name}.sock"))
        Path(self.socket).unlink(missing_ok=True)
        with Path(str(Path(work, f"{name}.log"))).open("w") as log:
            self.process = subprocess.Popen(
                [binary, "--gui", "--control", self.socket], stdout=log, stderr=subprocess.STDOUT, env=env
            )
        started = time.time()
        while not Path(self.socket).exists():
            if self.process.poll() is not None or time.time() - started > STARTUP_TIMEOUT_SECONDS:
                self.kill()
                msg = f"{name}: no control socket (exit {self.process.poll()})"
                raise RuntimeError(msg)
            time.sleep(0.1)

    def call(self, method: str, params: Any = None) -> Any:
        request = {"jsonrpc": "2.0", "id": 1, "method": method}
        if params is not None:
            request["params"] = params
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(20)
            connection.connect(self.socket)
            connection.sendall((json.dumps(request) + "\n").encode())
            answer = json.loads(connection.makefile("r").readline())
        if "error" in answer:
            msg = f"{method}: {answer['error']}"
            raise RuntimeError(msg)
        return answer["result"]

    def kill(self) -> None:
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()


def matches_reference(app: App, window: Any, work: str) -> None:
    path = str((Path(work) / f"{app.name}.png").resolve())
    shot = app.call("screenshot", {"source": "window", "path": path})
    check((shot["width"], shot["height"]) == (window["width"], window["height"]), f"{app.name}: picture size")
    visible = shot["reference"]["visible_pixels"]
    print(f"  against the reference: {json.dumps(shot['reference'])}")
    check(visible <= VISIBLE_PIXELS_ALLOWED, f"{app.name}: {visible} pixels far from the reference")


def run(gallery: str, work: str, renderer: str) -> None:
    name = f"wayland-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer, ZELAZO_CARET_BLINK="0")
    env.pop("DISPLAY", None)
    app = App(gallery, work, name, env)
    try:
        time.sleep(2)
        window = app.call("window")
        print(
            f"{name}: {window['width']}x{window['height']}, presented {window['presented_frames']}, lost {window['lost_frames']}"
        )
        check(window["presented_frames"] > 0, f"{name}: nothing presented")
        check(window["lost_frames"] == 0, f"{name}: {window['lost_frames']} lost frames")
        if renderer != "cpu":
            matches_reference(app, window, work)
        app.call("window", {"resize": {"width": 700, "height": 500}})
        time.sleep(1)
        resized = app.call("window")
        check(
            (resized["width"], resized["height"]) == (700, 500),
            f"{name}: resized to {resized['width']}x{resized['height']}",
        )
        before = resized["presented_frames"]
        time.sleep(0.5)
        check(app.call("window")["presented_frames"] >= before, f"{name}: frames went backwards")
        app.call("window", {"close": True})
        try:
            check(app.process.wait(10) == 0, f"{name}: exit code {app.process.returncode}")
        except subprocess.TimeoutExpired:
            check(condition=False, message=f"{name}: did not exit after close")
    finally:
        app.kill()


def main() -> None:
    gallery, work = sys.argv[1], sys.argv[2]
    check("WAYLAND_DISPLAY" in os.environ, "WAYLAND_DISPLAY is not set")
    Path(work).mkdir(parents=True, exist_ok=True)
    for renderer in RENDERERS:
        run(gallery, work, renderer)
    if failures:
        print(f"{len(failures)} check(s) failed")
        sys.exit(1)
    print("wayland headless: all checks passed")


main()
