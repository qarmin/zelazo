"""End-to-end check of a real window on the Windows desktop: the editor example runs with every way of drawing, Win32
input (SendInput) is the user and the control connection (a loopback port) is the observer. After the steps the pixels the
screen shows must be those of the reference CPU frame, and an idle or minimized window must present nothing.

The script takes over the mouse and keyboard for about a minute per run; the desktop must be unlocked.

usage: python -I tools/windows_e2e.py EDITOR_EXE WORK_DIR [RUN ...]
       RUN is RENDERER[:WGPU_BACKEND][:THREAD], for example gpu:dx12:1 cpu glow, where the renderer `software` is wgpu
       on a software adapter only (WARP, ZELAZO_GPU_SOFTWARE=1); without runs every one is checked.
"""

import base64
import io
import os
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live
import png_rgb
import win32
import windows_icons as icons
from live import fail, wait

TITLE = "zelazo editor"
EDITOR_ICON = Path(__file__).resolve().parent.parent / "examples/editor/assets/icon.ico"
EDGE_DELTA = 24
MAX_WORST_DELTA = 72
MAX_EDGE_SHARE = 1.0
RUNS = ("auto::1", "gpu:dx12:0", "gpu:vulkan:1", "gpu:gl:1", "software::1", "cpu::1", "cpu::0")
# The renderer of a run that draws with wgpu on a software adapter only (WARP), as a remote desktop or a VM without a GPU.
SOFTWARE = "software"
GLOW_REFUSAL = "used only on Linux"
DEFAULT_DPI = 96
WINDOW_AT = (100, 100)
DISCARD_BUTTON = "discard-buttons-discard"
# Windows 11 rounds a window's corners; at the client area's bottom corners the screen shows what lies behind.
ROUNDED_CORNER = 8
SCREEN_LAG = 10.0


@dataclass(frozen=True)
class Run:
    renderer: str
    backend: str
    thread: bool

    @staticmethod
    def parse(text: str) -> "Run":
        parts = [*text.split(":"), "", ""]
        return Run(parts[0], parts[1], parts[2] != "0")

    def name(self) -> str:
        return f"{self.renderer}-{self.backend or 'auto'}-thread{int(self.thread)}"

    def environment(self) -> dict[str, str]:
        env = dict(os.environ, ZELAZO_RENDERER=self.renderer, ZELAZO_CARET_BLINK="0")
        env.pop("ZELAZO_GPU_SOFTWARE", None)
        if self.renderer == "auto":
            del env["ZELAZO_RENDERER"]
        if self.renderer == SOFTWARE:
            env["ZELAZO_RENDERER"] = "gpu"
            env["ZELAZO_GPU_SOFTWARE"] = "1"
        env["ZELAZO_RENDER_THREAD"] = "1" if self.thread else "0"
        if self.backend:
            env["WGPU_BACKEND"] = self.backend
        else:
            env.pop("WGPU_BACKEND", None)
        return env


class Editor:
    """The running editor: its process, its control connection and its window."""

    def __init__(self, binary: str, work: Path, run: Run) -> None:
        self.work, self.run = work, run
        work.mkdir(parents=True, exist_ok=True)
        log_path = work / "editor.log"
        self.log = log_path.open("w")
        self.process = subprocess.Popen(
            [binary, "--gui", "--control", "127.0.0.1:0"],
            stdout=self.log,
            stderr=subprocess.STDOUT,
            env=run.environment(),
        )
        self.call = live.caller(live.connect(str(work), "editor", self.process, log_path))
        wait(lambda: self.call("window")["presented_frames"] >= 1, "the first frame", timeout=30.0)
        found: list[win32.Window] = []
        wait(lambda: bool(found.append(w) or True) if (w := win32.Window.find(TITLE)) else False, "the window")
        self.window = found[0]
        self.window.bring_to_front()
        # The window opens where the system puts it, perhaps under the pointer, whose hover would draw frames.
        _, _, right, bottom = self.window.outer()
        self.window.place(WINDOW_AT[0], WINDOW_AT[1], right - self.window.outer()[0], bottom - self.window.outer()[1])
        self.park_pointer()

    @staticmethod
    def park_pointer() -> None:
        win32.move_mouse(1, 1)

    def node(self, key: str) -> dict[str, Any]:
        return live.node(self.call, key)

    def texts(self) -> list[str]:
        return [n["text"] for n in self.call("tree")["nodes"] if n.get("text")]

    def status(self) -> str:
        return self.node("status").get("text") or ""

    def lines(self) -> int:
        return int(self.status().split()[0])

    def screen_point(self, key: str) -> tuple[int, int]:
        """The middle of a node on the screen: the tree is in layout units, the screen in pixels."""
        rect, scale = self.node(key)["rect"], self.call("window")["scale"]
        x, y = self.window.client_origin()
        return x + int((rect["x"] + rect["width"] / 2) * scale), y + int((rect["y"] + rect["height"] / 2) * scale)

    def click(self, key: str, times: int = 1) -> None:
        win32.click(*self.screen_point(key), times=times)

    def settle(self) -> dict[str, Any]:
        return live.settled(self.call, 0.3)

    def assert_shows_reference(self, step: str) -> dict[str, Any]:
        counters = self.settle()
        width, height = counters["width"], counters["height"]
        if self.window.client_size() != (width, height):
            fail(f"{step}: the client area is {self.window.client_size()}, the window drew {width}x{height}")
        x, y = self.window.client_origin()
        if not any(
            left <= x and top <= y and x + width <= right and y + height <= bottom
            for left, top, right, bottom in (monitor.bounds for monitor in win32.monitors())
        ):
            fail(
                f"{step}: the client area at {x},{y} ({width}x{height}) is not wholly on one monitor, its pixels cannot be read"
            )
        shown = self.window.client_pixels(width, height)
        png = base64.b64decode(self.call("screenshot")["data_base64"])
        reference_width, reference_height, reference = png_rgb.decode_rgb(png)
        if (reference_width, reference_height) != (width, height):
            fail(f"{step}: the reference is {reference_width}x{reference_height}, the window {width}x{height}")
        corner = round(ROUNDED_CORNER * self.window.dpi() / DEFAULT_DPI) if not self.window.is_maximized() else 0
        exact = counters["renderer"] == "cpu"
        # The screen may lag the counted present: WARP finishes a 4K frame seconds after `present` returned, and
        # meanwhile the compositor stretches the previous buffer over the window.
        deadline = time.time() + SCREEN_LAG
        while True:
            shown = mask_bottom_corners(shown, reference, width, height, corner)
            problem, verdict = compare(shown, reference, width * height, exact=exact)
            if not problem or time.time() > deadline:
                break
            time.sleep(0.5)
            shown = self.window.client_pixels(width, height)
        if problem:
            (self.work / f"reference-{step}.png").write_bytes(png)
            (self.work / f"shown-{step}.rgb").write_bytes(shown)
            fail(f"{step}: {problem}; reference PNG and raw screen RGB ({width}x{height}) in {self.work}")
        print(f"ok     {step}: {verdict} ({counters['presented_frames']} frames so far)")
        return counters

    def close(self) -> int:
        """The user's way out: the editor asks before it drops a text, and "Discard" answers it."""
        self.window.bring_to_front()
        self.window.close()
        wait(lambda: live.find_node(self.call, DISCARD_BUTTON) is not None, "the question about the unsaved text")
        if self.process.poll() is not None:
            fail("the window closed without waiting for the answer")
        self.click(DISCARD_BUTTON)
        try:
            code = self.process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            self.process.kill()
            fail("the window did not end its process within 15 s of the answer to WM_CLOSE")
        finally:
            self.log.close()
        return code


def mask_bottom_corners(shown: bytes, reference: bytes, width: int, height: int, size: int) -> bytes:
    masked = bytearray(shown)
    for y in range(max(height - size, 0), height):
        for x in [*range(min(size, width)), *range(max(width - size, 0), width)]:
            i = (y * width + x) * 3
            masked[i : i + 3] = reference[i : i + 3]
    return bytes(masked)


def compare(shown: bytes, reference: bytes, pixels: int, *, exact: bool) -> tuple[str | None, str]:
    if exact:
        different = sum(1 for i in range(0, len(shown), 3) if shown[i : i + 3] != reference[i : i + 3])
        problem = f"{different} pixels differ from the reference frame" if different else None
        return problem, "the screen shows the reference frame"
    worst, edges = 0, 0
    for i in range(0, len(shown), 3):
        delta = max(
            abs(shown[i] - reference[i]), abs(shown[i + 1] - reference[i + 1]), abs(shown[i + 2] - reference[i + 2])
        )
        worst = max(worst, delta)
        edges += delta > EDGE_DELTA
    share = 100.0 * edges / pixels
    problem = None
    if worst > MAX_WORST_DELTA or share > MAX_EDGE_SHARE:
        problem = f"largest difference {worst} (limit {MAX_WORST_DELTA}), {share:.3f}% of pixels differ by more than {EDGE_DELTA}"
    return problem, f"the GPU frame is within tolerance of the reference (worst {worst}, {share:.3f}% edge pixels)"


def check_run(binary: str, work: Path, run: Run) -> None:
    import windows_e2e_checks as checks  # noqa: PLC0415 - the checks import this module's Editor

    print(
        f"--- ZELAZO_RENDERER={run.renderer} WGPU_BACKEND={run.backend or '(auto)'} ZELAZO_RENDER_THREAD={int(run.thread)}"
    )
    editor = Editor(binary, work / run.name(), run)
    try:
        counters = checks.start(editor)
        icons.window_shows(editor.window, EDITOR_ICON)
        checks.idle(editor, counters)
        checks.typing(editor)
        checks.altgr(editor)
        checks.dead_keys(editor)
        checks.clipboard(editor)
        checks.wheel(editor)
        checks.resize(editor)
        checks.drag_resize(editor)
        checks.minimize(editor)
        checks.maximize(editor)
        checks.monitors(editor)
    except BaseException:
        editor.process.kill()
        raise
    code = editor.close()
    if code != 0:
        fail(f"the editor exited with {code} after WM_CLOSE, see {editor.work / 'editor.log'}")
    print("ok     close: WM_CLOSE asks about the text, the answer ends the process with 0")


def check_glow_refused(binary: str, work: Path) -> None:
    """Glow draws through EGL, which Windows has not: asking for it must end the window with that reason, not a panic."""
    env = dict(os.environ, ZELAZO_RENDERER="glow")
    work.mkdir(parents=True, exist_ok=True)
    finished = subprocess.run([binary, "--gui"], env=env, capture_output=True, text=True, timeout=60, check=False)
    output = finished.stdout + finished.stderr
    (work / "glow.log").write_text(output, encoding="utf-8")
    if finished.returncode == 0 or GLOW_REFUSAL not in output or "panicked" in output:
        fail(f"ZELAZO_RENDERER=glow ended with {finished.returncode}, see {work / 'glow.log'}")
    print(f"ok     glow: refused with exit code {finished.returncode} and the reason")


def main() -> None:
    # The console's code page (cp1250 on a Polish Windows) cannot print the typed text.
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8")
    if os.name != "nt":
        fail("this script drives the Windows desktop; on Linux run tools/test_window_xvfb.sh")
    binary, work = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2])
    icons.executable_has(binary, "zelazo editor")
    runs = [Run.parse(text) for text in (sys.argv[3:] or RUNS)]
    started = time.time()
    for run in runs:
        check_run(binary, work, run)
    if not sys.argv[3:]:
        check_glow_refused(binary, work)
    print(f"windows e2e passed: {len(runs)} runs in {time.time() - started:.0f} s")


if __name__ == "__main__":
    main()
