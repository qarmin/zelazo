"""The steps of tools/windows_e2e.py, each against a running editor: what the user does through Win32 and what the
window must show and report afterwards.
"""

import threading
import time
from typing import Any

import live
import win32
from live import fail, wait
from windows_e2e import DEFAULT_DPI, GL_API_NAMES, GLOW, SOFTWARE, Editor

MIN_LINES_AFTER_ADD = 1000
NOTCH = 120
PRECISE_STEP = 30
DRAG_STEPS = 8
DRAG_STEP_PIXELS = 25
MIN_FRAMES_DURING_DRAG = 3
NEW_SIZE = (900, 640)
SCALE_EPSILON = 1e-3
# Windows rounds a window's suggested size at a new scale to whole pixels.
UNITS_EPSILON = 2.0
MONITOR_MARGIN = 150
MOVE_STEPS = 20
# Physical pixels above the client area at 96 DPI where the title bar is (it is about 30 high).
TITLE_BAR_GRAB = 12
MAXIMIZED_SLACK = 16
WINDOW_HOME = (100, 100)


def start(editor: Editor) -> dict[str, Any]:
    counters = editor.assert_shows_reference("start")
    expected_scale = editor.window.dpi() / DEFAULT_DPI
    if abs(counters["scale"] - expected_scale) > SCALE_EPSILON:
        fail(f"the window is laid out for a scale of {counters['scale']}, the monitor has {expected_scale}")
    if counters["render_thread"] != editor.run.thread:
        fail(f"render_thread is {counters['render_thread']}, the run asked for {editor.run.thread}")
    print(f"       renderer {counters['renderer']}, {counters['backend']}, scale {counters['scale']}")
    if editor.run.renderer == "auto" and not counters["backend"].startswith("Dx12"):
        fail(f"without a choice the window draws with {counters['backend']}, DirectX 12 comes first on Windows")
    if editor.run.renderer in GLOW:
        level, backend = GL_API_NAMES[editor.run.backend], counters["backend"]
        if not (backend.startswith(f"{level} renderer") and backend.endswith("through WGL")):
            fail(f"the window draws with {backend}, the run asked for {level} through WGL")
    if editor.run.renderer == SOFTWARE and "(Cpu)" not in counters["backend"]:
        fail(f"ZELAZO_GPU_SOFTWARE=1 drew with {counters['backend']}, not with a software adapter")
    return counters


def idle(editor: Editor, counters: dict[str, Any]) -> None:
    editor.park_pointer()
    counters = editor.settle()
    time.sleep(1.0)
    now = editor.call("window")
    if now["presented_frames"] != counters["presented_frames"]:
        fail(f"an idle window presented {now['presented_frames'] - counters['presented_frames']} frames in a second")
    print("ok     idle: no frame presented in a second")


def typing(editor: Editor) -> None:
    editor.click("editor")
    win32.type_unicode("hello window")
    win32.chord("enter")
    # VK_PACKET strokes, as an on-screen keyboard or an input method sends: Polish letters and CJK whatever the layout.
    win32.type_unicode("Zażółć gęślą jaźń 日本")
    try:
        wait(lambda: editor.status().startswith("2 lines"), "two typed lines in the status line")
    except SystemExit:
        front = win32.Window.foreground()
        fail(
            f"typing reached nothing: status {editor.status()!r}, texts {editor.texts()[:8]}, "
            f"the foreground window {front.title() if front else None!r}"
        )
    texts = editor.texts()
    for expected in ("hello window", "Zażółć gęślą jaźń 日本"):
        if not any(expected in text for text in texts):
            fail(f"typed {expected!r}, the editor shows {texts[:12]}")
    editor.assert_shows_reference("typing")


def altgr(editor: Editor) -> None:
    """AltGr is Ctrl + Alt on Windows: with the Polish layout AltGr + A must type ą, not run a Ctrl or Alt shortcut."""
    before = editor.status()
    editor.window.switch_layout(win32.POLISH_PROGRAMMERS)
    try:
        win32.chord("ralt", "a")
        win32.chord("ralt", "s")
        win32.chord("shift", "ralt", "z")
        wait(lambda: any("ąśŻ" in text for text in editor.texts()), "AltGr + A, S and Shift + Z as ąśŻ")
    finally:
        editor.window.switch_layout("00000409")
    if not editor.status().startswith(before.split(",", 1)[0]):
        fail(f"AltGr changed the document's lines: {before!r} became {editor.status()!r}")
    print("ok     AltGr: the Polish layout types ąśŻ")


def dead_keys(editor: Editor) -> None:
    """A dead key types nothing and changes the next letter: on US-International ' then e is é, ' then space is '."""
    before = editor.status()
    installed = win32.installed_layouts()
    handle = editor.window.switch_layout(win32.US_INTERNATIONAL)
    try:
        # The first dead key after the layout changes does not combine in winit (EXTERNAL_DEPS.md winit).
        win32.chord("quote")
        win32.chord("space")
        win32.chord("quote")
        win32.chord("e")
        win32.chord("quote")
        win32.chord("space")
        win32.chord("shift", "quote")
        win32.chord("shift", "a")
        try:
            wait(
                lambda: any("é'Ä" in text for text in editor.texts()), "the dead keys of US-International", timeout=3.0
            )
        except SystemExit:
            last = [text for text in editor.texts() if "ąśŻ" in text]
            fail(f"US-International ' e ' space \" A typed {last!r}, expected é'Ä after ąśŻ")
    finally:
        editor.window.switch_layout("00000409")
        if handle and handle not in installed:
            win32.unload_layout(handle)
    if not editor.status().startswith(before.split(",", 1)[0]):
        fail(f"the dead keys changed the document's lines: {before!r} became {editor.status()!r}")
    print("ok     dead keys: US-International types é'Ä")


def clipboard(editor: Editor) -> None:
    win32.chord("shift", "home")
    win32.chord("ctrl", "c")
    wait(lambda: (win32.clipboard_text() or "").startswith("Zażółć"), "Ctrl+C to reach the Windows clipboard")
    copied = win32.clipboard_text()
    print(f"ok     copy: the Windows clipboard holds {copied!r}")
    lines = editor.lines()
    # What other Windows programs put on the clipboard: CRLF line breaks.
    win32.set_clipboard_text("first pasted\r\nsecond pasted")
    win32.chord("end")
    win32.chord("ctrl", "v")
    wait(lambda: editor.lines() == lines + 1, "a pasted CRLF break to make exactly one new line")
    carriage = [text for text in editor.texts() if "\r" in text]
    if carriage:
        fail(f"a pasted CRLF left carriage returns in the text: {carriage!r}")
    print("ok     paste: CRLF from the Windows clipboard is one line break, no carriage return stays")


def wheel(editor: Editor) -> None:
    editor.click("add-1k")
    wait(lambda: editor.lines() > MIN_LINES_AFTER_ADD, "a thousand more lines")
    win32.move_mouse(*editor.screen_point("editor"))

    def offset() -> float:
        return editor.node("editor")["scroll"]["offset_y"]

    start = offset()
    win32.wheel(-NOTCH)
    wait(lambda: offset() > start, "a wheel notch to scroll the editor")
    editor.settle()
    notch = offset() - start
    before = offset()
    # A precision touchpad sends fractions of a notch; four quarters must scroll as far as one notch.
    for _ in range(NOTCH // PRECISE_STEP):
        win32.wheel(-PRECISE_STEP)
    wait(lambda: offset() > before, "quarter notches to scroll")
    editor.settle()
    quarters = offset() - before
    if abs(quarters - notch) > notch * 0.1:
        fail(f"one notch scrolled {notch:.1f}, four quarter notches {quarters:.1f}")
    print(f"ok     wheel: a notch scrolls {notch:.1f} units, four quarter notches {quarters:.1f}")
    editor.assert_shows_reference("wheel")


def resize(editor: Editor) -> None:
    left, top, _, _ = editor.window.outer()
    editor.window.place(left, top, *NEW_SIZE)
    wait(lambda: editor.call("window")["width"] == editor.window.client_size()[0], "the new size to be drawn")
    editor.assert_shows_reference("resize")


def drag_resize(editor: Editor) -> None:
    """The user drags the right border: Windows runs its own modal loop until the button is let go, and the window must
    go on drawing its new sizes during it, not only once the drag ends."""
    editor.settle()
    left, top, right, bottom = editor.window.outer()
    x, y = right - 3, (top + bottom) // 2
    win32.move_mouse(x, y)
    seen: list[int] = []
    answered = threading.Event()

    # A connection of its own: the window serves several at once, and two threads on one would mix their answers.
    observer_call = live.caller(live.connect(str(editor.work), "editor", editor.process, editor.work / "editor.log"))

    def observe() -> None:
        while not answered.is_set():
            seen.append(observer_call("window")["width"])
            time.sleep(0.05)

    frames_before = editor.call("window")["presented_frames"]
    win32.press(down=True)
    observer = threading.Thread(target=observe, daemon=True)
    observer.start()
    try:
        for step in range(1, DRAG_STEPS + 1):
            win32.move_mouse(x + step * DRAG_STEP_PIXELS, y)
            time.sleep(0.12)
        during = editor.call("window")
    finally:
        win32.press(down=False)
        answered.set()
        observer.join(timeout=5)
    widths = sorted(set(seen))
    frames = during["presented_frames"] - frames_before
    if right - left == editor.window.outer()[2] - editor.window.outer()[0]:
        fail("the drag on the border did not resize the window (was the pointer on the border?)")
    if len(widths) < MIN_FRAMES_DURING_DRAG or frames < MIN_FRAMES_DURING_DRAG:
        fail(f"while the border was dragged the window drew {frames} frames and reported widths {widths}")
    print(f"ok     drag resize: {frames} frames and {len(widths)} widths while the border was held")
    editor.assert_shows_reference("drag-resize")


def minimize(editor: Editor) -> None:
    editor.window.show(win32.SW_MINIMIZE)
    wait(editor.window.is_minimized, "the window to be minimized")
    time.sleep(0.3)
    hidden = editor.call("window")
    editor.call("input", {"action": "type_text", "target": {"key": "editor"}, "text": " while minimized"})
    time.sleep(1.0)
    still = editor.call("window")
    if still["presented_frames"] != hidden["presented_frames"]:
        fail(f"a minimized window presented {still['presented_frames'] - hidden['presented_frames']} frames")
    editor.window.show(win32.SW_RESTORE)
    editor.window.bring_to_front()
    wait(lambda: editor.call("window")["presented_frames"] > still["presented_frames"], "a frame after restoring")
    if not any("while minimized" in text for text in editor.texts()):
        fail("text typed while minimized is not in the editor")
    editor.assert_shows_reference("restored")
    print("ok     minimize: nothing presented while minimized, the change shows once restored")


def maximize(editor: Editor) -> None:
    editor.window.show(win32.SW_MAXIMIZE)
    wait(lambda: editor.call("window")["width"] == editor.window.client_size()[0], "the maximized size to be drawn")
    editor.assert_shows_reference("maximized")
    editor.window.show(win32.SW_RESTORE)
    wait(lambda: editor.call("window")["width"] == editor.window.client_size()[0], "the restored size to be drawn")
    editor.assert_shows_reference("unmaximized")


def other_monitor(editor: Editor) -> tuple[win32.Monitor, win32.Monitor] | None:
    """The monitor the window is on and one with another scale, when the desktop has such."""
    here = editor.window.dpi()
    shown = [monitor for monitor in win32.monitors() if monitor.dpi == here]
    other = [monitor for monitor in win32.monitors() if monitor.dpi != here]
    return (shown[0], other[0]) if shown and other else None


def scale_reached(editor: Editor, monitor: win32.Monitor) -> dict[str, Any]:
    expected = monitor.dpi / DEFAULT_DPI
    wait(
        lambda: (
            abs(editor.call("window")["scale"] - expected) < SCALE_EPSILON
            and editor.call("window")["width"] == editor.window.client_size()[0]
        ),
        f"the window to be laid out for the scale {expected} of the monitor it is on",
    )
    return editor.settle()


def logical_width(counters: dict[str, Any]) -> float:
    return counters["width"] / counters["scale"]


def middle(monitor: win32.Monitor) -> tuple[int, int]:
    """Where to drop the grabbed title bar so the whole window lands on `monitor`: its work area's middle, high up."""
    left, top, right, _ = monitor.work
    return (left + right) // 2, top + MONITOR_MARGIN


def drag_title_bar(editor: Editor, to: tuple[int, int]) -> None:
    """Drags the window by its title bar with the mouse so that the grabbed point ends at `to`, as a user moves it."""
    x, y = editor.window.client_origin()
    grab = (x + editor.window.client_size()[0] // 3, y - round(TITLE_BAR_GRAB * editor.window.dpi() / DEFAULT_DPI))
    win32.move_mouse(*grab)
    time.sleep(0.2)
    win32.press(down=True)
    try:
        for step in range(1, MOVE_STEPS + 1):
            win32.move_mouse(
                grab[0] + (to[0] - grab[0]) * step // MOVE_STEPS, grab[1] + (to[1] - grab[1]) * step // MOVE_STEPS
            )
            time.sleep(0.04)
    finally:
        win32.press(down=False)
    editor.park_pointer()


def monitors(editor: Editor) -> None:
    """Monitors with different scales: the window moved by the program and dragged by the user between them must lay
    itself out for the scale it is on, keep its size in layout units and show the reference frame on each; then it is
    maximized on the other monitor. Skipped on a desktop with one scale."""
    pair = other_monitor(editor)
    if pair is None:
        print("skip   monitors: every monitor has the same scale")
        return
    home, away = pair
    before = editor.settle()
    units = logical_width(before)

    editor.window.place(away.work[0] + MONITOR_MARGIN, away.work[1] + MONITOR_MARGIN, *editor.window.outer_size())
    moved = scale_reached(editor, away)
    if abs(logical_width(moved) - units) > UNITS_EPSILON:
        fail(f"moved to scale {moved['scale']} the window is {logical_width(moved)} units wide, it was {units}")
    print(
        f"ok     moved to the other monitor: scale {before['scale']} -> {moved['scale']}, still {units:.0f} units wide"
    )
    editor.assert_shows_reference(f"scale-{moved['scale']}")

    drag_title_bar(editor, middle(home))
    back = scale_reached(editor, home)
    if abs(logical_width(back) - units) > UNITS_EPSILON:
        fail(f"dragged back the window is {logical_width(back)} units wide, it was {units}")
    print(f"ok     dragged back by the title bar: scale {back['scale']}, {logical_width(back):.0f} units wide")
    editor.assert_shows_reference("dragged-back")

    drag_title_bar(editor, middle(away))
    dragged = scale_reached(editor, away)
    print(f"ok     dragged across again: scale {dragged['scale']}, {logical_width(dragged):.0f} units wide")
    editor.assert_shows_reference("dragged-across")

    editor.window.show(win32.SW_MAXIMIZE)
    wait(editor.window.is_maximized, "the window to maximize on the other monitor")
    work_width = away.work[2] - away.work[0]
    wait(lambda: editor.call("window")["width"] >= work_width - MAXIMIZED_SLACK, "the maximized width to be drawn")
    editor.assert_shows_reference("maximized-on-other-monitor")
    editor.window.show(win32.SW_RESTORE)
    wait(lambda: not editor.window.is_maximized(), "the window to come back from maximized")

    editor.window.place(*WINDOW_HOME, *editor.window.outer_size())
    scale_reached(editor, home)
    editor.assert_shows_reference("home-again")
