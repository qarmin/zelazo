"""The buttons of the title bar winit draws on GNOME, pressed with a pointer of the compositor (mutter's RemoteDesktop
D-Bus interface) in a private headless mutter (tools/test_title_bar_mutter.sh).

The window closes only when close was both pressed and released: not when a press in the content or on maximize is let
go over it. A button of the content let go over the title is not held any more. (Maximize and minimize are carried out
by winit itself on any release over them, docs/EXTERNAL_DEPS.md winit, so they are not checked.)

usage: mutter_title_bar_e2e.py GALLERY_BINARY WORK_DIR   (WAYLAND_DISPLAY from mutter; needs python3-gi)
"""

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

from gi.repository import Gio, GLib  # pyrefly: ignore[missing-import]
from mutter_e2e import App

BTN_LEFT = 0x110
SETTLE_SECONDS = 0.2
HEADER = 35
# The middle of the monitor, where mutter puts a new window.
PROBE = (960.0, 540.0)
SLIDE_STEPS = 20
PROBES = 20
EXIT_SECONDS = 10
# From the right edge of the window to the middle of a button of sctk-adwaita.
CLOSE_FROM_RIGHT = 24
BUTTON_STEP = 37
REMOTE = "org.gnome.Mutter.RemoteDesktop"
EXPECTED_ARGC = 3

failures: list[str] = []


def check(condition: object, message: str) -> None:
    print(f"{'ok' if condition else 'FAILED'}: {message}")
    if not condition:
        failures.append(message)


class Pointer:
    def __init__(self) -> None:
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        path = self.call("/org/gnome/Mutter/RemoteDesktop", REMOTE, "CreateSession", None).unpack()[0]
        self.session = path
        self.call(path, f"{REMOTE}.Session", "Start", None)

    def call(self, path: str, interface: str, method: str, args: GLib.Variant | None) -> GLib.Variant:
        return self.bus.call_sync(REMOTE, path, interface, method, args, None, Gio.DBusCallFlags.NONE, 5000)

    def move_by(self, dx: float, dy: float) -> None:
        self.call(
            self.session,
            f"{REMOTE}.Session",
            "NotifyPointerMotionRelative",
            GLib.Variant("(dd)", (float(dx), float(dy))),
        )

    def button(self, *, down: bool) -> None:
        self.call(self.session, f"{REMOTE}.Session", "NotifyPointerButton", GLib.Variant("(ib)", (BTN_LEFT, down)))
        time.sleep(SETTLE_SECONDS)

    def move_to(self, x: float, y: float) -> None:
        """To a place on the screen, from the corner the pointer cannot leave."""
        self.move_by(-10000, -10000)
        self.move_by(x, y)
        time.sleep(SETTLE_SECONDS)

    def slide(self, start: tuple[float, float], end: tuple[float, float]) -> None:
        """From `start`, where the pointer is, to `end` in steps, as a hand moves."""
        for _ in range(SLIDE_STEPS):
            self.move_by((end[0] - start[0]) / SLIDE_STEPS, (end[1] - start[1]) / SLIDE_STEPS)
            time.sleep(0.02)
        time.sleep(SETTLE_SECONDS)


def content_origin(pointer: Pointer, log: Path) -> tuple[float, float]:
    """Where the content of the window is on the screen: what the window was told about a pointer put over it."""
    entered: list[tuple[str, str]] = []
    # The first motion only makes the compositor offer a pointer, which the window then has to take.
    for _ in range(PROBES):
        pointer.move_to(*PROBE)
        entered = re.findall(
            r"wl_pointer#\d+\.enter\(\d+, wl_surface#\d+, ([\d.-]+), ([\d.-]+)\)", log.read_text(errors="replace")
        )
        if entered:
            break
    else:
        msg = f"no window under {PROBE}"
        raise RuntimeError(msg)
    x, y = entered[-1]
    return PROBE[0] - float(x), PROBE[1] - float(y)


def first_button(node: Any) -> Any:
    """The rectangle of the first button of the tree."""
    if isinstance(node, dict):
        if node.get("role") == "button" and "rect" in node:
            return node["rect"]
        node = list(node.values())
    if isinstance(node, list):
        return next(filter(None, map(first_button, node)), None)
    return None


def check_buttons(app: App, pointer: Pointer, log: Path) -> None:
    time.sleep(2)
    window = app.call("window")
    size = (window["width"], window["height"])
    left, top = content_origin(pointer, log)
    middle = top - HEADER / 2
    close = (left + size[0] - CLOSE_FROM_RIGHT, middle)
    maximize = (close[0] - BUTTON_STEP, middle)
    title = (left + size[0] / 2, middle)
    rect = first_button(app.call("tree"))
    button = (left + rect["x"] + rect["width"] / 2, top + rect["y"] + rect["height"] / 2)
    print(f"content at {left},{top}, {size[0]}x{size[1]}")

    def drag(start: tuple[float, float], end: tuple[float, float]) -> None:
        pointer.move_to(*start)
        pointer.button(down=True)
        pointer.slide(start, end)
        pointer.button(down=False)

    def pressed() -> bool:
        return '"pressed": true' in json.dumps(app.call("tree"))

    def stays_open(message: str) -> None:
        running = app.process.poll() is None
        check(running, message)
        if not running:
            sys.exit(1)

    pointer.move_to(*button)
    pointer.button(down=True)
    check(pressed(), "a button in the content is held down")
    pointer.slide(button, title)
    pointer.button(down=False)
    check(not pressed(), "let go over the title, it is not held any more")
    drag(button, close)
    stays_open("pressed in the content, released over close")
    drag(maximize, close)
    stays_open("pressed on maximize, released over close")
    drag(close, button)
    stays_open("pressed on close, released in the content")
    drag(close, close)
    try:
        check(app.process.wait(EXIT_SECONDS) == 0, f"a click on close closes the window ({app.process.returncode})")
    except subprocess.TimeoutExpired:
        check(condition=False, message="a click on close closes the window")


def main() -> None:
    if len(sys.argv) != EXPECTED_ARGC:
        print(__doc__)
        sys.exit(2)
    gallery, work = sys.argv[1:]
    Path(work).mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, ZELAZO_RENDERER="cpu", WAYLAND_DEBUG="client")
    env.pop("DISPLAY", None)
    pointer = Pointer()
    app = App(gallery, work, "title-bar", env)
    try:
        check_buttons(app, pointer, Path(work, "title-bar.log"))
    finally:
        app.kill()
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
