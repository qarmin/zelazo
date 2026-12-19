"""End-to-end check of a real window: the editor example runs under X (Xvfb in tools/test_window_xvfb.sh), xdotool is
the user, the control socket is the observer. After every step the pixels X shows must be the pixels of the reference
CPU frame, and an idle window must present nothing.

usage: window_e2e.py EDITOR_BINARY WORK_DIR CLIPBOARD_PROBE   (DISPLAY must point at an X server without a window manager)
"""

import base64
import json
import os
import socket
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from typing import Any

import live
from live import fail, wait

EDGE_DELTA = 24
MAX_WORST_DELTA = 72
NO_GPU_ERROR_CODE = -32009
MIN_STATUS_LINES = 1000
NEW_WINDOW_WIDTH = 900
MIN_BLINKS = 2
MAX_BLINKS = 5
MAX_CHANNEL_DELTA = 8
MIN_PANEL_PIXELS = 2000

TITLE = "zelazo editor"
GLOW_DRAW_CALLS = 24


def gpu_ms(micros: float) -> str:
    return "not measured" if micros is None else f"{micros / 1000:.2f} ms"


IDLE_CPU_SECONDS = 0.2


class Window:
    def __init__(self, binary: str, work: str) -> None:
        self.work = work
        self.socket_path = str(Path(work, "editor.sock"))
        Path(self.socket_path).unlink(missing_ok=True)
        self.log = Path(work, "editor.log").open("w")  # noqa: SIM115 - stays open for the process lifetime
        self.process = subprocess.Popen(
            [binary, "--gui", "--control", self.socket_path], stdout=self.log, stderr=subprocess.STDOUT
        )
        deadline = time.time() + 20
        while not Path(self.socket_path).exists():
            if self.process.poll() is not None or time.time() > deadline:
                fail(f"the editor did not start, see {self.log.name}")
            time.sleep(0.05)
        self.connection = socket.socket(socket.AF_UNIX)
        self.connection.connect(self.socket_path)
        self.reader = self.connection.makefile("r")
        self.next_id = 0
        self.wait(lambda: self.call("window")["presented_frames"] >= 1, "the first frame")
        self.id = self.xdo("search", "--name", TITLE).split()[0]
        self.xdo("windowfocus", self.id)

    def call(self, method: str, params: Any = None) -> Any:
        self.next_id += 1
        request = {"jsonrpc": "2.0", "id": self.next_id, "method": method}
        if params is not None:
            request["params"] = params
        self.connection.sendall((json.dumps(request) + "\n").encode())
        answer = json.loads(self.reader.readline())
        if "error" in answer:
            fail(f"{method} {params}: {answer['error']}")
        return answer["result"]

    def wait(self, condition: Callable[..., Any], what: str, timeout: float = 10.0) -> None:
        wait(condition, what, timeout)

    def xdo(self, *args: str) -> str:
        return subprocess.run(["xdotool", *args], check=True, capture_output=True, text=True).stdout

    def node(self, key: str) -> dict[str, Any]:
        for node in self.call("tree")["nodes"]:
            if node["key"] == key:
                return node
        return fail(f"no node {key} in the tree")

    def center(self, key: str) -> tuple[int, int]:
        # The tree is in units of layout, the X pointer in pixels.
        rect, scale = self.node(key)["rect"], self.call("window")["scale"]
        return int((rect["x"] + rect["width"] / 2) * scale), int((rect["y"] + rect["height"] / 2) * scale)

    def click(self, key: str) -> None:
        x, y = self.center(key)
        self.xdo("mousemove", str(x), str(y), "click", "1")

    def text(self, key: str) -> Any:
        return self.node(key).get("text")

    def settle(self) -> Any:
        """Waits until the window has stopped presenting, then returns the counters."""
        return live.settled(self.call, 0.3)

    def screen_and_reference(self, step: str) -> tuple[Any, ...]:
        """The pixels on the screen and those of the reference frame as RGB bytes, with the counters."""
        counters = self.settle()
        width, height = counters["width"], counters["height"]
        png = str(Path(self.work, "reference.png"))
        with Path(png).open("wb") as file:
            file.write(base64.b64decode(self.call("screenshot")["data_base64"]))
        reference = subprocess.run(["convert", png, "-depth", "8", "rgb:-"], check=True, capture_output=True).stdout
        shown = subprocess.run(
            ["import", "-window", "root", "-crop", f"{width}x{height}+0+0", "-depth", "8", "rgb:-"],
            check=True,
            capture_output=True,
        ).stdout
        if len(reference) != width * height * 3 or len(shown) != len(reference):
            fail(f"{step}: {len(shown)} bytes on screen, {len(reference)} in the reference for {width}x{height}")
        return shown, reference, counters

    def assert_shows_reference(self, step: str) -> Any:
        shown, reference, counters = self.screen_and_reference(step)
        width, height = counters["width"], counters["height"]
        if counters["renderer"] == "cpu":
            different = sum(1 for i in range(0, len(shown), 3) if shown[i : i + 3] != reference[i : i + 3])
            problem = f"{different} pixels differ from the reference frame" if different else None
            verdict = "the screen shows the reference frame"
        else:
            # The GPU draws the same display list itself: glyph edges may differ by a quarter of full coverage
            # (subpixel positions are rounded for the atlas), nothing may differ by more.
            deltas = [abs(a - b) for a, b in zip(shown, reference, strict=False)]
            worst = max(deltas)
            edges = sum(1 for i in range(0, len(deltas), 3) if max(deltas[i : i + 3]) > EDGE_DELTA)
            share = 100.0 * edges / (width * height)
            problem = None
            # The share grows with the amount of text: a window full of code lines has about 0.6% edge pixels.
            if worst > MAX_WORST_DELTA or share > 1.0:
                problem = (
                    f"largest difference {worst} (limit 72), {share:.3f}% of pixels differ by more than 24 (limit 1%)"
                )
            verdict = f"the GPU frame is within tolerance of the reference (worst {worst}, {share:.3f}% edge pixels)"
        if problem:
            subprocess.run(["import", "-window", "root", str(Path(self.work, f"shown-{step}.png"))], check=False)
            fail(f"{step}: {problem}, pictures in {self.work}")
        print(f"ok     {step}: {verdict} ({counters['presented_frames']} frames so far)")
        return counters

    def assert_reads_back(self, step: str) -> None:
        """The frame the renderer drew, read back from the graphics card, is the picture the screen shows and the
        answer says how far it is from the reference."""
        counters = self.settle()
        png = str(Path(self.work, f"drawn-{step}.png"))
        self.connection.sendall(
            (
                json.dumps(
                    {"jsonrpc": "2.0", "id": 1, "method": "screenshot", "params": {"source": "window", "path": png}}
                )
                + "\n"
            ).encode()
        )
        answer = json.loads(self.reader.readline())
        if counters["renderer"] == "cpu":
            if answer.get("error", {}).get("code") != NO_GPU_ERROR_CODE:
                fail(f"{step}: a window without a graphics card in between answered {answer}")
            print(f"ok     {step}: no window frame to read where the window shows the reference frame itself")
            return
        if "error" in answer:
            fail(f"{step}: reading the window frame back failed: {answer['error']}")
        result, (width, height) = answer["result"], (counters["width"], counters["height"])
        if (result["width"], result["height"]) != (width, height):
            fail(f"{step}: the frame read back is {result['width']}x{result['height']}, the window {width}x{height}")
        drawn = subprocess.run(["convert", png, "-depth", "8", "rgb:-"], check=True, capture_output=True).stdout
        shown, reference, _ = self.screen_and_reference(step)
        if drawn != shown:
            different = sum(1 for i in range(0, len(shown), 3) if shown[i : i + 3] != drawn[i : i + 3])
            fail(f"{step}: {different} pixels read back differ from the screen, pictures in {self.work}")
        deltas = [
            max(abs(a - b) for a, b in zip(drawn[i : i + 3], reference[i : i + 3], strict=False))
            for i in range(0, len(drawn), 3)
        ]
        counted = {
            "differing_pixels": sum(1 for d in deltas if d),
            "visible_pixels": sum(1 for d in deltas if d > EDGE_DELTA),
            "max_delta": max(deltas),
        }
        if result["reference"] != counted:
            fail(f"{step}: the answer says {result['reference']}, the pictures say {counted}")
        print(f"ok     {step}: the frame read back is the screen pixel for pixel, {counted} from the reference")

    def close(self) -> None:
        self.process.terminate()
        self.process.wait(timeout=10)
        self.log.close()


def check_start(window: Window) -> dict:
    counters = window.assert_shows_reference("start")
    if counters["scale"] != float(os.environ.get("WINIT_X11_SCALE_FACTOR", "1")):
        fail(f"the window is laid out for a display scale of {counters['scale']}")
    threaded = os.environ.get("ZELAZO_RENDER_THREAD") != "0"
    if counters["render_thread"] != threaded:
        fail(
            f"render_thread is {counters['render_thread']} with ZELAZO_RENDER_THREAD={os.environ.get('ZELAZO_RENDER_THREAD')}"
        )
    where = "a render thread" if threaded else "the window's thread"
    print(f"       renderer {counters['renderer']} on {where}, {counters['backend']}")
    return counters


def cpu_seconds(process: subprocess.Popen) -> float | None:
    stat = Path(f"/proc/{process.pid}/stat")
    if not stat.exists():
        return None
    fields = stat.read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def check_idle(window: Window, counters: dict) -> None:
    before = cpu_seconds(window.process)
    time.sleep(1.0)
    after = cpu_seconds(window.process)
    idle = window.call("window")
    if idle["presented_frames"] != counters["presented_frames"]:
        fail(f"an idle window presented {idle['presented_frames'] - counters['presented_frames']} frames")
    # A window that builds frames which change nothing presents none and still keeps a core busy.
    if before is not None and after is not None and after - before > IDLE_CPU_SECONDS:
        fail(f"an idle window took {after - before:.2f} s of CPU in a second")
    print("ok     idle: no frame presented in a second, CPU stays low")


def check_typing(window: Window, counters: dict) -> None:
    window.click("editor")
    window.xdo("type", "--delay", "10", "hello window")
    window.xdo("key", "Return")
    window.xdo("type", "--delay", "10", "second line")
    window.wait(lambda: "2 lines" in (window.text("status") or ""), "typed text in the status line")
    typed = window.assert_shows_reference("typing")
    window.assert_reads_back("typing")
    per_key = (typed["uploaded_bytes"] - counters["uploaded_bytes"]) / 24
    whole = typed["width"] * typed["height"] * 4
    if per_key > whole / 4:
        fail(f"a key press uploads {per_key:.0f} bytes on average, the whole window is {whole}")
    print(f"ok     typing: {per_key:.0f} bytes sent to the GPU per key, the pixels of the window are {whole}")
    # wgpu draws every quad with one program in one call; glow has a program per class of quads (what Vivante
    # needs) and draws a call per run of one class, which the editor's frame has about 17 of.
    glow = typed["backend"].startswith("OpenGL")
    budget = GLOW_DRAW_CALLS if glow else 1
    if typed["renderer"] == "gpu" and typed["draw_calls"] > budget:
        fail(f"a frame took {typed['draw_calls']} draw calls, {budget} are enough")


def check_clipboard(window: Window, probe: str) -> None:
    window.xdo("key", "shift+Home")
    window.xdo("key", "ctrl+c")
    if window.call("clipboard")["text"] != "second line":
        fail(f"Shift+Home and Ctrl+C copied {window.call('clipboard')['text']!r}")
    print("ok     keyboard chords: Shift+Home selects, Ctrl+C copies")

    outside = subprocess.run([probe, "get"], check=True, capture_output=True, text=True).stdout
    if outside != "second line":
        fail(f"another program reads {outside!r} from the clipboard after Ctrl+C in the window")
    owner = subprocess.Popen([probe, "set", "from outside"], stdout=subprocess.PIPE, text=True)
    if owner.stdout is None:
        fail("the clipboard probe has no stdout pipe")
    try:
        owner.stdout.readline()
        window.xdo("key", "End")
        window.xdo("key", "ctrl+v")
        window.wait(
            lambda: any("second linefrom outside" in (n.get("text") or "") for n in window.call("tree")["nodes"]),
            "text copied in another program to be pasted with Ctrl+V",
        )
    finally:
        owner.terminate()
        owner.wait(timeout=10)
    print("ok     clipboard: another program reads what the window copied, the window pastes what it copied")


def check_wheel_and_fonts(window: Window) -> None:
    window.click("add-1k")
    window.wait(lambda: int((window.text("status") or "0").split()[0]) > MIN_STATUS_LINES, "a thousand more lines")
    x, y = window.center("editor")
    window.xdo("mousemove", str(x), str(y))
    for _ in range(4):
        window.xdo("click", "5")
        window.call("tree")
    window.assert_shows_reference("wheel")
    if window.call("window")["system_fonts"]:
        fail("a window scanned the system fonts before a text needed them")
    if window.node("editor")["scroll"]["offset_y"] <= 0:
        fail("the wheel did not scroll the editor")
    # The reference comes from the same display list and cannot show missing lines: count the rows on screen.
    box = window.node("editor")["rect"]
    rows = [n for n in window.call("tree")["nodes"] if n["key"].startswith("editor-row-")]
    shown = [n for n in rows if box["y"] - 18 < n["rect"]["y"] < box["y"] + box["height"]]
    if len(shown) < int(box["height"] // 18) - 1:
        fail(f"after the wheel only {len(shown)} lines are on the visible part of the editor")

    window.call("input", {"action": "type_text", "target": {"key": "editor"}, "text": "日本"})
    window.wait(lambda: window.call("window")["system_fonts"], "the system fonts to draw what the bundled ones lack")
    print("ok     system fonts: scanned once a text needs them")


def check_pointer_and_resize(window: Window) -> None:
    window.click("undo")
    window.xdo("mousemove", "5", "5")
    window.click("undo")
    window.assert_shows_reference("hover-and-click")

    window.xdo("windowsize", window.id, "900", "640")
    window.wait(lambda: window.call("window")["width"] == NEW_WINDOW_WIDTH, "the new size")
    window.assert_shows_reference("resize")

    x, y = window.center("line-0") if any(n["key"] == "line-0" for n in window.call("tree")["nodes"]) else (120, 200)
    window.xdo("mousemove", str(x), str(y), "click", "--repeat", "2", "--delay", "60", "1")
    last = window.assert_shows_reference("double-click")
    print(
        f"       last frame: paint {last['last_paint_us'] / 1000:.1f} ms, present {last['last_present_us'] / 1000:.1f} ms,"
        f" slowest paint {last['slowest_paint_us'] / 1000:.1f} ms, gpu {gpu_ms(last['last_gpu_us'])};"
        f" {last['instances']} quads, {last['glyphs']} glyphs,"
        f" {last['atlas_glyphs']} glyph variants in the atlas"
    )


def check_caret(window: Window) -> None:
    window.click("editor")
    steady = window.settle()
    window.call("window", {"caret_blink": True})
    time.sleep(1.7)
    blinking = window.call("window", {"caret_blink": False})
    blinks = blinking["presented_frames"] - steady["presented_frames"]
    if not MIN_BLINKS <= blinks <= MAX_BLINKS:
        fail(f"a blinking caret presented {blinks} frames in 1.7 s, 3 are expected")
    print(f"ok     caret: {blinks} frames in 1.7 s of blinking, none while steady")
    window.assert_shows_reference("caret-steady-again")


def check_overlay(window: Window, work: str) -> None:
    before = window.settle()
    if not window.call("window", {"debug_overlay": True})["debug_overlay"]:
        fail("the overlay did not turn on")
    window.wait(
        lambda: window.call("window")["presented_frames"] > before["presented_frames"], "a frame with the overlay"
    )
    shown, reference, counters = window.screen_and_reference("overlay")
    subprocess.run(["import", "-window", "root", str(Path(work, "overlay.png"))], check=False)
    width = counters["width"]
    panel = sum(
        1
        for y in range(8, 60)
        for x in range(width - 200, width - 8)
        if max(abs(shown[i] - reference[i]) for i in range((y * width + x) * 3, (y * width + x) * 3 + 3))
        > MAX_CHANNEL_DELTA
    )
    if panel < MIN_PANEL_PIXELS:
        fail(f"overlay: only {panel} pixels of the top right corner differ from the reference frame")
    time.sleep(0.5)
    idle = window.call("window")
    if idle["presented_frames"] != counters["presented_frames"]:
        fail("the overlay keeps the window presenting while nothing happens")
    print(f"ok     overlay: the panel covers {panel} pixels, the screenshot stays clean, idle presents nothing")
    window.xdo("key", "F12")
    window.wait(lambda: not window.call("window")["debug_overlay"], "F12 to hide the overlay")
    window.assert_shows_reference("overlay-off")


def check_frozen_clock(window: Window) -> None:
    window.call("window", {"clock_frozen": True})
    frozen_at = window.call("clock")["now_ms"]
    time.sleep(0.3)
    if window.call("clock")["now_ms"] != frozen_at:
        fail("a frozen clock moved while the window waited")
    if window.call("clock", {"advance_ms": 500})["now_ms"] != frozen_at + 500:
        fail("a frozen clock did not move by what the request advanced it")
    window.call("window", {"clock_frozen": False})
    time.sleep(0.3)
    thawed = window.call("clock")["now_ms"]
    if not frozen_at + 700 <= thawed < frozen_at + 3000:
        fail(f"a thawed clock went on from {thawed}, frozen at {frozen_at} and advanced by 500")
    print("ok     frozen clock: stands while the window waits, moves by requests, runs on when thawed")


def main() -> None:
    binary, work, probe = sys.argv[1], sys.argv[2], sys.argv[3]
    Path(work).mkdir(parents=True, exist_ok=True)
    window = Window(binary, work)
    try:
        counters = check_start(window)
        check_idle(window, counters)
        check_typing(window, counters)
        check_clipboard(window, probe)
        check_wheel_and_fonts(window)
        check_pointer_and_resize(window)
        check_caret(window)
        check_overlay(window, work)
        check_frozen_clock(window)
    finally:
        window.close()
    print("window e2e passed")


if __name__ == "__main__":
    main()
