"""End-to-end checks that need a real compositor with a window manager, run inside a private headless GNOME mutter
(tools/test_window_mutter.sh starts it in its own D-Bus session, so its monitor can be changed without touching the
desktop's).

Wayland: the monitor's scale changes under an open gallery (whole and fractional, up and back to 1) and every renderer
follows: the window's scale and physical size, no lost frames, and the GPU's picture the reference frame's. A camera wall
drawing on a large monitor at scale 1 moves to a small one at 1.5 when the large one is turned off, and back when it
returns, without a lost frame and with the picture of the frame it drew. A camera wall resized 18 times 50 ms apart
ends at the last size, with the reference's picture, and keeps drawing. Wayland and X11: a full screen gallery fills
the monitor (an X11 window manager does not make a window of fixed size full screen), and a resizable and a fixed one switched by the `window` method's `fullscreen` fill it and go back to their size, twice; at monitor scale 2 a fixed and a
borderless gallery keep their size (X11: the window manager cannot maximize them, only the fixed one has its frame) and
an unscaled one has its size in pixels of the screen. X11 through Xwayland: a minimized camera wall (mutter sets _NET_WM_STATE_HIDDEN, which a window under a compositor gets instead of
being obscured) stops drawing and tells its streams they are hidden, and draws again once restored.

usage: mutter_e2e.py GALLERY_BINARY CAMERA_WALL_BINARY WORK_DIR   (WAYLAND_DISPLAY and DISPLAY from mutter)
"""

import json
import os
import re
import socket
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

STARTUP_TIMEOUT_SECONDS = 30
SCALE_TOLERANCE = 1e-3
MIN_PRESENTED_FRAMES = 10
EXPECTED_ARGC = 4

CAMERAS = 4
SCALES = [1.25, 1.6666666269302368, 2.0, 1.0]
VISIBLE_PIXELS_ALLOWED = 64
MINIMIZED_CPU_PERCENT_ALLOWED = 5.0
LARGE, SMALL = "Meta-0", "Meta-1"
LARGE_SIZE = (2560, 1600)
GALLERY_SIZE = (860, 620)
SMALL_SCALE = 1.5
RESIZES = [(500, 400), (1600, 1000), (700, 900), (2000, 1300), (640, 360), (1280, 720)]
DISPLAY_CONFIG = [
    "gdbus",
    "call",
    "--session",
    "--dest",
    "org.gnome.Mutter.DisplayConfig",
    "--object-path",
    "/org/gnome/Mutter/DisplayConfig",
    "--method",
]

failures = []


def check(condition: object, message: str) -> None:
    if not condition:
        print(f"FAILED: {message}")
        failures.append(message)


def apply_monitors(layout: list[tuple[str, int, float]]) -> None:
    """Applies `layout`, a list of (connector, x, scale) with the first one primary; connectors left out are off."""
    state = subprocess.run(
        [*DISPLAY_CONFIG, "org.gnome.Mutter.DisplayConfig.GetCurrentState"], capture_output=True, text=True, check=True
    ).stdout
    header = re.match(r"\(uint32 (\d+),", state)
    if header is None:
        msg = f"GetCurrentState answered without a serial: {state[:80]}"
        raise RuntimeError(msg)
    serial = header.group(1)
    modes = dict(re.findall(r"\(\('([^']+)', '[^']*', '[^']*', '[^']*'\), \[\('([^']+)'", state))
    monitors = ", ".join(
        f"({x}, 0, {scale}, 0, {'true' if index == 0 else 'false'}, [('{connector}', '{modes[connector]}', @a{{sv}} {{}})])"
        for index, (connector, x, scale) in enumerate(layout)
    )
    # Method 1 is temporary: nothing is written to monitors.xml.
    subprocess.run(
        [*DISPLAY_CONFIG, "org.gnome.Mutter.DisplayConfig.ApplyMonitorsConfig", serial, "1", f"[{monitors}]", "{}"],
        capture_output=True,
        text=True,
        check=True,
    )


class App:
    def __init__(self, binary: str, work: str, name: str, env: dict[str, str], args: Any = ()) -> None:
        self.socket = str(Path(work, f"{name}.sock"))
        Path(self.socket).unlink(missing_ok=True)
        with Path(str(Path(work, f"{name}.log"))).open("w") as log:
            self.process = subprocess.Popen(
                [binary, "--gui", "--control", self.socket, *args], stdout=log, stderr=subprocess.STDOUT, env=env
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

    def cpu_seconds(self) -> float:
        with Path(f"/proc/{self.process.pid}/stat").open() as stat:
            fields = stat.read().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    def close(self, name: str) -> None:
        self.call("window", {"close": True})
        try:
            check(self.process.wait(10) == 0, f"{name}: exit code {self.process.returncode}")
        except subprocess.TimeoutExpired:
            check(condition=False, message=f"{name}: did not exit after close")
        self.kill()

    def kill(self) -> None:
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()


def matches_reference(app: App, window: Any, label: str, work: str) -> None:
    path = str((Path(work) / f"{label}.png").resolve())
    shot = app.call("screenshot", {"source": "window", "path": path})
    check(
        (shot["width"], shot["height"]) == (window["width"], window["height"]),
        f"{label}: window picture {shot['width']}x{shot['height']}, window {window['width']}x{window['height']}",
    )
    visible = shot["reference"]["visible_pixels"]
    print(f"  against the reference: {json.dumps(shot['reference'])}")
    check(visible <= VISIBLE_PIXELS_ALLOWED, f"{label}: {visible} pixels far from the reference")


def output_removed(camera_wall: str, work: str, renderer: str) -> None:
    name = f"output-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer)
    env.pop("DISPLAY", None)
    apply_monitors([(LARGE, 0, 1.0), (SMALL, 2560, SMALL_SCALE)])
    time.sleep(1)
    app = App(camera_wall, work, name, env)
    try:
        time.sleep(2)
        start = app.call("window")
        check(start["scale"] == 1.0, f"{name}: starts at scale {start['scale']}")
        for label, layout in [
            ("large off", [(SMALL, 0, SMALL_SCALE)]),
            ("large back", [(LARGE, 0, 1.0), (SMALL, 2560, SMALL_SCALE)]),
        ]:
            before = app.call("window")
            apply_monitors(layout)
            time.sleep(2)
            window = app.call("window")
            print(
                f"{name} {label}: {window['width']}x{window['height']} scale {window['scale']:.4g}, "
                f"presented {window['presented_frames'] - before['presented_frames']}, lost {window['lost_frames']}"
            )
            if label == "large off":
                check(window["scale"] == SMALL_SCALE, f"{name}: scale {window['scale']} on the small monitor")
            check(window["presented_frames"] > before["presented_frames"], f"{name}: nothing presented, {label}")
            check(window["lost_frames"] == 0, f"{name}: {window['lost_frames']} lost frames, {label}")
            if renderer != "cpu":
                matches_reference(app, window, f"{name}-{label.replace(' ', '-')}", work)
        app.close(name)
    finally:
        app.kill()
        apply_monitors([(LARGE, 0, 1.0)])


def resizes(camera_wall: str, work: str, renderer: str) -> None:
    name = f"resize-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer)
    env.pop("DISPLAY", None)
    app = App(camera_wall, work, name, env)
    try:
        time.sleep(2)
        before = app.call("window")
        for _ in range(3):
            for width, height in RESIZES:
                app.call("window", {"resize": {"width": width, "height": height}})
                time.sleep(0.05)
        time.sleep(1.5)
        window = app.call("window")
        # A frame built for a size the compositor has already replaced may be lost, so lost frames are only reported.
        print(
            f"{name}: {window['width']}x{window['height']}, presented {window['presented_frames'] - before['presented_frames']}, "
            f"lost {window['lost_frames']}"
        )
        check(
            (window["width"], window["height"]) == RESIZES[-1], f"{name}: ends at {window['width']}x{window['height']}"
        )
        if renderer != "cpu":
            matches_reference(app, window, name, work)
        time.sleep(1)
        after = app.call("window")
        check(after["presented_frames"] > window["presented_frames"] + 10, f"{name}: stopped drawing after the resizes")
        app.close(name)
    finally:
        app.kill()


def fullscreen(gallery: str, work: str, platform: str, renderer: str) -> None:
    name = f"fullscreen-{platform}-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer)
    env.pop("DISPLAY" if platform == "wayland" else "WAYLAND_DISPLAY", None)
    app = App(gallery, work, name, env, ["--window-mode", "fullscreen"])
    try:
        time.sleep(2)
        window = app.call("window")
        print(f"{name}: {window['width']}x{window['height']}, lost {window['lost_frames']}")
        check((window["width"], window["height"]) == LARGE_SIZE, f"{name}: {window['width']}x{window['height']}")
        check(window["presented_frames"] > 0, f"{name}: nothing presented")
        check(window["lost_frames"] == 0, f"{name}: {window['lost_frames']} lost frames")
        if renderer != "cpu":
            matches_reference(app, window, name, work)
        app.close(name)
    finally:
        app.kill()


def fullscreen_toggles(gallery: str, work: str, platform: str, renderer: str) -> None:
    """A resizable and a fixed gallery asked over the protocol to fill the monitor do, with the reference's picture,
    and go back to their size when asked to leave it (an X11 window manager refuses a window of fixed size until its
    limits are let go)."""
    for mode in ["resizable", "fixed"]:
        name = f"fullscreen-toggle-{mode}-{platform}-{renderer}"
        env = dict(os.environ, ZELAZO_RENDERER=renderer)
        env.pop("DISPLAY" if platform == "wayland" else "WAYLAND_DISPLAY", None)
        app = App(gallery, work, name, env, ["--window-mode", mode])
        try:
            time.sleep(2)
            for round_trip in range(2):
                app.call("window", {"fullscreen": True})
                time.sleep(1.5)
                window = app.call("window")
                print(
                    f"{name} full screen {round_trip}: {window['width']}x{window['height']}, lost {window['lost_frames']}"
                )
                check(
                    (window["width"], window["height"]) == LARGE_SIZE,
                    f"{name}: {window['width']}x{window['height']} full screen",
                )
                if renderer != "cpu":
                    matches_reference(app, window, f"{name}-full-{round_trip}", work)
                app.call("window", {"fullscreen": False})
                time.sleep(1.5)
                window = app.call("window")
                print(f"{name} back {round_trip}: {window['width']}x{window['height']}, lost {window['lost_frames']}")
                check(
                    (window["width"], window["height"]) == GALLERY_SIZE,
                    f"{name}: {window['width']}x{window['height']} after full screen",
                )
                if renderer != "cpu":
                    matches_reference(app, window, f"{name}-back-{round_trip}", work)
            if mode == "fixed" and platform == "x11":
                subprocess.run(
                    ["wmctrl", "-i", "-r", x11_window_of(app.process.pid), "-b", "add,maximized_vert,maximized_horz"],
                    check=True,
                )
                time.sleep(1)
                window = app.call("window")
                check(
                    (window["width"], window["height"]) == GALLERY_SIZE,
                    f"{name}: {window['width']}x{window['height']} maximized after full screen",
                )
            app.close(name)
        finally:
            app.kill()


def x11_window_of(pid: int) -> str:
    lines = subprocess.run(["wmctrl", "-lp"], capture_output=True, text=True, check=True).stdout.splitlines()
    return next(line.split()[0] for line in lines if line.split()[2] == str(pid))


def x11_frame_extents(window_id: str) -> tuple[int, ...] | None:
    """The window manager's frame around the window (left, right, top, bottom), or None when it draws none."""
    answer = subprocess.run(
        ["xprop", "-id", window_id, "_NET_FRAME_EXTENTS"], capture_output=True, text=True, check=True
    ).stdout
    found = re.search(r"= ([\d, ]+)$", answer.strip())
    return tuple(int(value) for value in found.group(1).split(",")) if found else None


def window_modes(gallery: str, work: str, platform: str, renderer: str) -> None:
    """At monitor scale 2: a fixed and a borderless window have the size they asked for (on Wayland in pixels of the
    scale, Xwayland stays at scale 1), the window manager cannot maximize them on X11 and frames only the fixed one, and
    an unscaled window has exactly its size in pixels of the screen at scale 1. On Wayland each keeps its size in units
    of layout (an unscaled one in pixels) when the monitor goes back to scale 1."""
    apply_monitors([(LARGE, 0, 2.0)])
    time.sleep(1)
    try:
        for mode, args in [
            ("fixed", ["--window-mode", "fixed"]),
            ("borderless", ["--window-mode", "borderless"]),
            ("unscaled", ["--unscaled"]),
            ("fixed-unscaled", ["--window-mode", "fixed", "--unscaled"]),
        ]:
            unscaled = "--unscaled" in args
            held = "--window-mode" in args
            name = f"{mode}-{platform}-{renderer}"
            env = dict(os.environ, ZELAZO_RENDERER=renderer)
            env.pop("DISPLAY" if platform == "wayland" else "WAYLAND_DISPLAY", None)
            app = App(gallery, work, name, env, args)
            try:
                time.sleep(2)
                window = app.call("window")
                scale = 2.0 if platform == "wayland" and not unscaled else 1.0
                expected = tuple(round(side * scale) for side in GALLERY_SIZE)
                print(
                    f"{name}: {window['width']}x{window['height']} scale {window['scale']}, lost {window['lost_frames']}"
                )
                check(window["scale"] == scale, f"{name}: scale {window['scale']}")
                check((window["width"], window["height"]) == expected, f"{name}: {window['width']}x{window['height']}")
                check(window["presented_frames"] > 0, f"{name}: nothing presented")
                check(window["lost_frames"] == 0, f"{name}: {window['lost_frames']} lost frames")
                if renderer != "cpu":
                    matches_reference(app, window, name, work)
                if platform == "x11":
                    window_id = x11_window_of(app.process.pid)
                    frame = x11_frame_extents(window_id)
                    check((frame is None) == (mode == "borderless"), f"{name}: window manager's frame {frame}")
                    subprocess.run(
                        ["wmctrl", "-i", "-r", window_id, "-b", "add,maximized_vert,maximized_horz"], check=True
                    )
                    time.sleep(1)
                    window = app.call("window")
                    kept = (window["width"], window["height"]) == expected
                    check(kept == held, f"{name}: {window['width']}x{window['height']} once maximized")
                if platform == "wayland":
                    apply_monitors([(LARGE, 0, 1.0)])
                    time.sleep(2)
                    window = app.call("window")
                    print(f"{name} at monitor scale 1: {window['width']}x{window['height']} scale {window['scale']}")
                    check(window["scale"] == 1.0, f"{name}: scale {window['scale']} at monitor scale 1")
                    check(
                        (window["width"], window["height"]) == GALLERY_SIZE,
                        f"{name}: {window['width']}x{window['height']} at monitor scale 1",
                    )
                    apply_monitors([(LARGE, 0, 2.0)])
                    time.sleep(1)
                app.close(name)
            finally:
                app.kill()
    finally:
        apply_monitors([(LARGE, 0, 1.0)])


def scale_changes(gallery: str, work: str, renderer: str) -> None:
    name = f"scale-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer)
    env.pop("DISPLAY", None)
    app = App(gallery, work, name, env)
    try:
        time.sleep(2)
        start = app.call("window")
        check(start["scale"] == 1.0, f"{name}: starts at scale {start['scale']}")
        logical = (start["width"] / start["scale"], start["height"] / start["scale"])
        for scale in SCALES:
            before = app.call("window")
            apply_monitors([(LARGE, 0, scale)])
            time.sleep(2)
            window = app.call("window")
            expected = (round(logical[0] * scale), round(logical[1] * scale))
            print(
                f"{name} {scale:.4g}: {window['width']}x{window['height']} scale {window['scale']:.4g}, "
                f"presented {window['presented_frames'] - before['presented_frames']}, lost {window['lost_frames']}"
            )
            check(
                abs(window["scale"] - scale) < SCALE_TOLERANCE,
                f"{name}: scale {window['scale']} after the monitor's {scale}",
            )
            check(
                abs(window["width"] - expected[0]) <= 1 and abs(window["height"] - expected[1]) <= 1,
                f"{name}: {window['width']}x{window['height']} at {scale}, expected {expected[0]}x{expected[1]}",
            )
            check(window["presented_frames"] > before["presented_frames"], f"{name}: nothing presented at {scale}")
            check(window["lost_frames"] == 0, f"{name}: {window['lost_frames']} lost frames at {scale}")
            if renderer != "cpu":
                matches_reference(app, window, f"{name}-{scale:.4g}", work)
        app.close(name)
    finally:
        app.kill()


def minimize(camera_wall: str, work: str, renderer: str) -> None:
    name = f"minimize-{renderer}"
    env = dict(os.environ, ZELAZO_RENDERER=renderer)
    env.pop("WAYLAND_DISPLAY", None)
    app = App(camera_wall, work, name, env, ["--res", "720", "--cameras", str(CAMERAS)])

    def phase(label: str) -> tuple[int, float, int]:
        before, cpu_before, started = app.call("window"), app.cpu_seconds(), time.time()
        time.sleep(3)
        after, cpu_after = app.call("window"), app.cpu_seconds()
        presented = after["presented_frames"] - before["presented_frames"]
        cpu = 100 * (cpu_after - cpu_before) / (time.time() - started)
        videos = app.call("stats")["videos"].values()
        visible = sum(video["showing"]["state"] == "visible" for video in videos)
        print(f"{name} {label}: presented {presented}, CPU {cpu:.1f}%, {visible} streams visible")
        return presented, cpu, visible

    try:
        time.sleep(2)
        presented, _, visible = phase("shown")
        check(presented > MIN_PRESENTED_FRAMES, f"{name}: only {presented} frames while shown")
        check(visible == CAMERAS, f"{name}: {visible} streams visible while shown")
        app.call("window", {"minimized": True})
        time.sleep(1.5)
        presented, cpu, visible = phase("minimized")
        check(presented <= 1, f"{name}: {presented} frames while minimized")
        check(cpu <= MINIMIZED_CPU_PERCENT_ALLOWED, f"{name}: {cpu:.1f}% CPU while minimized")
        check(visible == 0, f"{name}: {visible} streams visible while minimized")
        app.call("window", {"minimized": False})
        time.sleep(1.5)
        presented, _, visible = phase("restored")
        check(presented > MIN_PRESENTED_FRAMES, f"{name}: only {presented} frames after restore")
        check(visible == CAMERAS, f"{name}: {visible} streams visible after restore")
        app.close(name)
    finally:
        app.kill()


def main() -> None:
    if len(sys.argv) != EXPECTED_ARGC:
        print(__doc__)
        sys.exit(2)
    gallery, camera_wall, work = sys.argv[1:]
    Path(work).mkdir(parents=True, exist_ok=True)
    apply_monitors([(LARGE, 0, 1.0)])
    for renderer in ["gpu", "glow", "cpu"]:
        scale_changes(gallery, work, renderer)
    for renderer in ["gpu", "glow", "cpu"]:
        output_removed(camera_wall, work, renderer)
    for renderer in ["gpu", "glow", "cpu"]:
        resizes(camera_wall, work, renderer)
    for platform in ["wayland", "x11"]:
        for renderer in ["gpu", "glow", "cpu"]:
            fullscreen(gallery, work, platform, renderer)
            fullscreen_toggles(gallery, work, platform, renderer)
            window_modes(gallery, work, platform, renderer)
    for renderer in ["gpu", "glow", "cpu"]:
        minimize(camera_wall, work, renderer)
    if failures:
        print(f"mutter e2e: {len(failures)} failed")
        sys.exit(1)
    print("mutter e2e passed")


if __name__ == "__main__":
    main()
