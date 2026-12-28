"""The user of a Windows desktop for the window end-to-end scripts, through ctypes: finds a window, moves, sizes and
minimizes it, sends real mouse and keyboard input with SendInput, reads and writes the clipboard and reads the pixels the
screen shows. Windows only; the process is made per-monitor DPI aware first, so every coordinate is a physical pixel.
"""

import ctypes
import time
from ctypes import wintypes
from dataclasses import dataclass
from typing import Any


def library(name: str) -> Any:
    # The tools are type checked for Linux (pyproject.toml), where ctypes has no Windows names.
    return ctypes.WinDLL(name, use_last_error=True)  # pyrefly: ignore[missing-attribute]


def last_error() -> int:
    return ctypes.get_last_error()  # pyrefly: ignore[missing-attribute]


user32 = library("user32")
gdi32 = library("gdi32")
kernel32 = library("kernel32")
shcore = library("shcore")

DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = ctypes.c_void_p(-4)
user32.SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)

INPUT_MOUSE, INPUT_KEYBOARD = 0, 1
KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, KEYEVENTF_EXTENDEDKEY = 0x2, 0x4, 0x1
MOUSEEVENTF_MOVE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP = 0x1, 0x2, 0x4
MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP = 0x8, 0x10
MOUSEEVENTF_WHEEL, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_VIRTUALDESK = 0x800, 0x8000, 0x4000
WHEEL_DELTA = 120
VK = {
    "shift": 0x10,
    "ctrl": 0x11,
    "alt": 0x12,
    "ralt": 0xA5,
    "enter": 0x0D,
    "home": 0x24,
    "end": 0x23,
    "f12": 0x7B,
    "escape": 0x1B,
    "space": 0x20,
    "quote": 0xDE,
    "down": 0x28,
    "windows": 0x5B,
}
EXTENDED = {VK["ralt"], VK["home"], VK["end"], VK["down"], VK["windows"]}
SW_MINIMIZE, SW_MAXIMIZE, SW_RESTORE = 6, 3, 9
SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW = 0x2, 0x1, 0x4, 0x40
HWND_TOPMOST, HWND_NOTOPMOST = -1, -2
WM_SETTEXT, WM_CLOSE, WM_INPUTLANGCHANGEREQUEST, WM_COMMAND = 0xC, 0x10, 0x50, 0x111
IDOK, IDCANCEL = 1, 2
# The file name field of the common choosers: cmb13 of dlgs.h when opening, the edit with id 1001 when saving.
FILE_NAME_FIELDS = (0x47C, 0x3E9)
CF_UNICODETEXT, GMEM_MOVEABLE = 13, 0x2
SRCCOPY, CAPTUREBLT = 0x00CC0020, 0x40000000
SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN = 76, 77, 78, 79
KLF_ACTIVATE = 0x1
POLISH_PROGRAMMERS = "00000415"
# US-International, part of every Windows: the apostrophe is a dead key, ' then e types é.
US_INTERNATIONAL = "00020409"


class MouseInput(ctypes.Structure):
    _fields_ = (
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    )


class KeyboardInput(ctypes.Structure):
    _fields_ = (
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    )


class HardwareInput(ctypes.Structure):
    _fields_ = (("uMsg", wintypes.DWORD), ("wParamL", wintypes.WORD), ("wParamH", wintypes.WORD))


class InputUnion(ctypes.Union):
    _fields_ = (("mi", MouseInput), ("ki", KeyboardInput), ("hi", HardwareInput))


class Input(ctypes.Structure):
    _fields_ = (("type", wintypes.DWORD), ("u", InputUnion))


class BitmapInfoHeader(ctypes.Structure):
    _fields_ = (
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    )


# Handles are pointers: without these signatures ctypes passes them as 32-bit ints.
SIGNATURES: list[tuple[Any, Any, list[Any]]] = [
    (user32.FindWindowW, wintypes.HWND, [wintypes.LPCWSTR, wintypes.LPCWSTR]),
    (user32.GetDC, wintypes.HDC, [wintypes.HWND]),
    (user32.ReleaseDC, ctypes.c_int, [wintypes.HWND, wintypes.HDC]),
    (user32.ClientToScreen, wintypes.BOOL, [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]),
    (user32.GetClientRect, wintypes.BOOL, [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]),
    (user32.GetWindowRect, wintypes.BOOL, [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]),
    (user32.GetDpiForWindow, wintypes.UINT, [wintypes.HWND]),
    (user32.EnumDisplayMonitors, wintypes.BOOL, [wintypes.HDC, ctypes.c_void_p, ctypes.c_void_p, wintypes.LPARAM]),
    (user32.GetMonitorInfoW, wintypes.BOOL, [wintypes.HMONITOR, ctypes.c_void_p]),
    (shcore.GetDpiForMonitor, ctypes.c_long, [wintypes.HMONITOR, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p]),
    (
        user32.SetWindowPos,
        wintypes.BOOL,
        [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT],
    ),
    (user32.SetForegroundWindow, wintypes.BOOL, [wintypes.HWND]),
    (user32.GetForegroundWindow, wintypes.HWND, []),
    (user32.GetClassNameW, ctypes.c_int, [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]),
    (user32.SendMessageW, ctypes.c_ssize_t, [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, ctypes.c_void_p]),
    (user32.GetDlgCtrlID, ctypes.c_int, [wintypes.HWND]),
    (user32.EnumChildWindows, wintypes.BOOL, [wintypes.HWND, ctypes.c_void_p, wintypes.LPARAM]),
    (user32.FindWindowExW, wintypes.HWND, [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]),
    (user32.GetDlgItem, wintypes.HWND, [wintypes.HWND, ctypes.c_int]),
    (user32.GetWindowThreadProcessId, wintypes.DWORD, [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]),
    (user32.IsWindowVisible, wintypes.BOOL, [wintypes.HWND]),
    (user32.GetWindowTextW, ctypes.c_int, [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]),
    (user32.ShowWindow, wintypes.BOOL, [wintypes.HWND, ctypes.c_int]),
    (user32.IsIconic, wintypes.BOOL, [wintypes.HWND]),
    (user32.IsZoomed, wintypes.BOOL, [wintypes.HWND]),
    (user32.PostMessageW, wintypes.BOOL, [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]),
    (user32.LoadKeyboardLayoutW, ctypes.c_void_p, [wintypes.LPCWSTR, wintypes.UINT]),
    (user32.UnloadKeyboardLayout, wintypes.BOOL, [ctypes.c_void_p]),
    (user32.GetKeyboardLayoutList, ctypes.c_int, [ctypes.c_int, ctypes.c_void_p]),
    (user32.OpenClipboard, wintypes.BOOL, [wintypes.HWND]),
    (user32.GetClipboardData, wintypes.HANDLE, [wintypes.UINT]),
    (user32.SetClipboardData, wintypes.HANDLE, [wintypes.UINT, wintypes.HANDLE]),
    (gdi32.CreateCompatibleDC, wintypes.HDC, [wintypes.HDC]),
    (gdi32.CreateCompatibleBitmap, wintypes.HBITMAP, [wintypes.HDC, ctypes.c_int, ctypes.c_int]),
    (gdi32.SelectObject, wintypes.HGDIOBJ, [wintypes.HDC, wintypes.HGDIOBJ]),
    (gdi32.DeleteObject, wintypes.BOOL, [wintypes.HGDIOBJ]),
    (gdi32.DeleteDC, wintypes.BOOL, [wintypes.HDC]),
    (
        gdi32.BitBlt,
        wintypes.BOOL,
        [
            wintypes.HDC,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            wintypes.HDC,
            ctypes.c_int,
            ctypes.c_int,
            wintypes.DWORD,
        ],
    ),
    (
        gdi32.GetDIBits,
        ctypes.c_int,
        [wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT],
    ),
    (kernel32.GlobalAlloc, wintypes.HGLOBAL, [wintypes.UINT, ctypes.c_size_t]),
    (kernel32.GlobalLock, ctypes.c_void_p, [wintypes.HGLOBAL]),
    (kernel32.GlobalUnlock, wintypes.BOOL, [wintypes.HGLOBAL]),
]
for function, result, arguments in SIGNATURES:
    function.restype, function.argtypes = result, arguments


def send(*inputs: Input) -> None:
    array = (Input * len(inputs))(*inputs)
    if user32.SendInput(len(inputs), array, ctypes.sizeof(Input)) != len(inputs):
        message = f"SendInput was blocked (error {last_error()}); is the desktop locked or a UAC prompt open?"
        raise OSError(message)


def key_input(vk: int = 0, scan: int = 0, flags: int = 0) -> Input:
    if vk in EXTENDED:
        flags |= KEYEVENTF_EXTENDEDKEY
    return Input(INPUT_KEYBOARD, InputUnion(ki=KeyboardInput(vk, scan, flags, 0, 0)))


def mouse_input(flags: int, dx: int = 0, dy: int = 0, data: int = 0) -> Input:
    return Input(INPUT_MOUSE, InputUnion(mi=MouseInput(dx, dy, data & 0xFFFFFFFF, flags, 0, 0)))


def type_unicode(text: str, pause: float = 0.01) -> None:
    """Text as VK_PACKET key strokes: what an on-screen keyboard or an input method sends, whatever the layout."""
    for character in text:
        units = character.encode("utf-16-le")
        for i in range(0, len(units), 2):
            unit = int.from_bytes(units[i : i + 2], "little")
            send(
                key_input(scan=unit, flags=KEYEVENTF_UNICODE),
                key_input(scan=unit, flags=KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            )
        time.sleep(pause)


def chord(*names: str) -> None:
    """Presses the keys in order and lets them go in reverse: `chord("ctrl", "c")`; a single letter is its virtual key."""
    codes = [VK[name] if name in VK else ord(name.upper()) for name in names]
    send(*[key_input(code) for code in codes], *[key_input(code, flags=KEYEVENTF_KEYUP) for code in reversed(codes)])
    time.sleep(0.05)


def move_mouse(x: int, y: int) -> None:
    left, top = user32.GetSystemMetrics(SM_XVIRTUALSCREEN), user32.GetSystemMetrics(SM_YVIRTUALSCREEN)
    width, height = user32.GetSystemMetrics(SM_CXVIRTUALSCREEN), user32.GetSystemMetrics(SM_CYVIRTUALSCREEN)
    ax, ay = ((x - left) * 65535) // max(width - 1, 1), ((y - top) * 65535) // max(height - 1, 1)
    send(mouse_input(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, ax, ay))
    time.sleep(0.03)


def press(*, down: bool) -> None:
    send(mouse_input(MOUSEEVENTF_LEFTDOWN if down else MOUSEEVENTF_LEFTUP))
    time.sleep(0.03)


def click(x: int, y: int, times: int = 1) -> None:
    move_mouse(x, y)
    for _ in range(times):
        press(down=True)
        press(down=False)


def context_click(x: int, y: int) -> None:
    move_mouse(x, y)
    send(mouse_input(MOUSEEVENTF_RIGHTDOWN))
    time.sleep(0.03)
    send(mouse_input(MOUSEEVENTF_RIGHTUP))


def wheel(delta: int) -> None:
    """One wheel event: 120 is a notch away from the user (up), a precision touchpad sends fractions of it."""
    send(mouse_input(MOUSEEVENTF_WHEEL, data=delta))
    time.sleep(0.03)


class MonitorInfo(ctypes.Structure):
    _fields_ = (
        ("cbSize", wintypes.DWORD),
        ("rcMonitor", wintypes.RECT),
        ("rcWork", wintypes.RECT),
        ("dwFlags", wintypes.DWORD),
    )


@dataclass(frozen=True)
class Monitor:
    """A monitor in physical pixels of the virtual desktop, with its work area (without the taskbar) and its DPI."""

    bounds: tuple[int, int, int, int]
    work: tuple[int, int, int, int]
    dpi: int
    primary: bool


MonitorEnumProc = ctypes.WINFUNCTYPE(  # pyrefly: ignore[missing-attribute]
    wintypes.BOOL, wintypes.HMONITOR, wintypes.HDC, ctypes.POINTER(wintypes.RECT), wintypes.LPARAM
)
MDT_EFFECTIVE_DPI = 0
MONITORINFOF_PRIMARY = 1


def monitors() -> list[Monitor]:
    found: list[Monitor] = []

    def visit(handle: int, _dc: int, _rect: Any, _data: int) -> bool:
        info = MonitorInfo(cbSize=ctypes.sizeof(MonitorInfo))
        user32.GetMonitorInfoW(handle, ctypes.byref(info))
        dpi_x, dpi_y = ctypes.c_uint(), ctypes.c_uint()
        shcore.GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, ctypes.byref(dpi_x), ctypes.byref(dpi_y))
        bounds, work = info.rcMonitor, info.rcWork
        found.append(
            Monitor(
                (bounds.left, bounds.top, bounds.right, bounds.bottom),
                (work.left, work.top, work.right, work.bottom),
                dpi_x.value,
                bool(info.dwFlags & MONITORINFOF_PRIMARY),
            )
        )
        return True

    user32.EnumDisplayMonitors(None, None, MonitorEnumProc(visit), 0)
    return found


class Window:
    def __init__(self, hwnd: int) -> None:
        self.hwnd = hwnd

    @staticmethod
    def find(title: str, class_name: str | None = None) -> "Window | None":
        hwnd = user32.FindWindowW(class_name, title)
        return Window(hwnd) if hwnd else None

    @staticmethod
    def foreground() -> "Window | None":
        hwnd = user32.GetForegroundWindow()
        return Window(hwnd) if hwnd else None

    def descendant(self, identifiers: tuple[int, ...]) -> int | None:
        """The first window anywhere under this one whose control id is one of `identifiers`: the controls of the
        Vista chooser sit several windows deep, where `GetDlgItem` does not look."""
        found: list[int] = []

        def visit(hwnd: int, _: int) -> bool:
            if user32.GetDlgCtrlID(hwnd) in identifiers:
                found.append(hwnd)
                return False
            return True

        user32.EnumChildWindows(self.hwnd, EnumWindowsProc(visit), 0)
        return found[0] if found else None

    def file_name_field(self) -> int | None:
        """The edit field the open or save chooser reads the file name from, inside its combo box when it has one."""
        control = self.descendant(FILE_NAME_FIELDS)
        if control is None:
            return None
        if Window(control).class_name() == "Edit":
            return control
        inner = user32.FindWindowExW(control, None, "ComboBox", None) or control
        return user32.FindWindowExW(inner, None, "Edit", None) or None

    def set_file_name(self, text: str) -> bool:
        """Writes the file name by message: no keyboard, so nothing the user does interferes."""
        field = self.file_name_field()
        return field is not None and bool(user32.SendMessageW(field, WM_SETTEXT, 0, ctypes.c_wchar_p(text)))

    def command(self, identifier: int) -> None:
        """Presses a dialog's button by its identifier (`IDOK`, `IDCANCEL`), as a click on it would."""
        user32.SendMessageW(self.hwnd, WM_COMMAND, identifier, user32.GetDlgItem(self.hwnd, identifier) or 0)

    def title(self) -> str:
        buffer = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(self.hwnd, buffer, len(buffer))
        return buffer.value

    def class_name(self) -> str:
        buffer = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(self.hwnd, buffer, len(buffer))
        return buffer.value

    def client_origin(self) -> tuple[int, int]:
        point = wintypes.POINT(0, 0)
        user32.ClientToScreen(self.hwnd, ctypes.byref(point))
        return point.x, point.y

    def client_size(self) -> tuple[int, int]:
        rect = wintypes.RECT()
        user32.GetClientRect(self.hwnd, ctypes.byref(rect))
        return rect.right - rect.left, rect.bottom - rect.top

    def outer(self) -> tuple[int, int, int, int]:
        rect = wintypes.RECT()
        user32.GetWindowRect(self.hwnd, ctypes.byref(rect))
        return rect.left, rect.top, rect.right, rect.bottom

    def outer_size(self) -> tuple[int, int]:
        left, top, right, bottom = self.outer()
        return right - left, bottom - top

    def dpi(self) -> int:
        return user32.GetDpiForWindow(self.hwnd)

    def bring_to_front(self) -> None:
        # Windows hands the foreground only to the process that had the last input; a key press makes it this one's.
        send(key_input(VK["alt"]), key_input(VK["alt"], flags=KEYEVENTF_KEYUP))
        user32.SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW)
        user32.SetForegroundWindow(self.hwnd)
        time.sleep(0.2)

    def release_top(self) -> None:
        user32.SetWindowPos(self.hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE)

    def is_foreground(self) -> bool:
        return user32.GetForegroundWindow() == self.hwnd

    def place(self, x: int, y: int, width: int, height: int) -> None:
        user32.SetWindowPos(self.hwnd, None, x, y, width, height, SWP_NOZORDER)

    def show(self, command: int) -> None:
        user32.ShowWindow(self.hwnd, command)

    def is_maximized(self) -> bool:
        return bool(user32.IsZoomed(self.hwnd))

    def is_minimized(self) -> bool:
        return bool(user32.IsIconic(self.hwnd))

    def close(self) -> None:
        user32.PostMessageW(self.hwnd, WM_CLOSE, 0, 0)

    def switch_layout(self, layout: str) -> int:
        """Asks the window to type with another keyboard layout (`00000415` is Polish (Programmers)): AltGr + A is ą.
        Returns the layout's handle, for `unload_layout` when the user does not have it."""
        handle = user32.LoadKeyboardLayoutW(layout, KLF_ACTIVATE)
        user32.PostMessageW(self.hwnd, WM_INPUTLANGCHANGEREQUEST, 0, handle or 0)
        time.sleep(0.3)
        return handle or 0

    def client_pixels(self, width: int, height: int) -> bytes:
        """What the screen shows in the window's client area as RGB bytes, rows from the top."""
        x, y = self.client_origin()
        return screen_pixels(x, y, width, height)


def installed_layouts() -> set[int]:
    count = user32.GetKeyboardLayoutList(0, None)
    handles = (ctypes.c_void_p * count)()
    user32.GetKeyboardLayoutList(count, handles)
    return {handle or 0 for handle in handles}


def unload_layout(handle: int) -> None:
    """Takes a layout loaded only for a test out of the user's list again."""
    user32.UnloadKeyboardLayout(handle)


EnumWindowsProc = ctypes.WINFUNCTYPE(  # pyrefly: ignore[missing-attribute]
    wintypes.BOOL, wintypes.HWND, wintypes.LPARAM
)


def windows_titled(title: str, class_name: str) -> list[Window]:
    """The visible top-level windows of this class whose title starts with `title`, whatever process made them."""
    found: list[Window] = []

    def visit(hwnd: int, _: int) -> bool:
        window = Window(hwnd)
        if user32.IsWindowVisible(hwnd) and window.class_name() == class_name and window.title().startswith(title):
            found.append(window)
        return True

    user32.EnumWindows(EnumWindowsProc(visit), 0)
    return found


def screen_pixels(x: int, y: int, width: int, height: int) -> bytes:
    screen = user32.GetDC(None)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    previous = gdi32.SelectObject(memory, bitmap)
    try:
        if not gdi32.BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY | CAPTUREBLT):
            message = f"BitBlt failed (error {last_error()})"
            raise OSError(message)
        header = BitmapInfoHeader(ctypes.sizeof(BitmapInfoHeader), width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
        buffer = ctypes.create_string_buffer(width * height * 4)
        gdi32.GetDIBits(memory, bitmap, 0, height, buffer, ctypes.byref(header), 0)
    finally:
        gdi32.SelectObject(memory, previous)
        gdi32.DeleteObject(bitmap)
        gdi32.DeleteDC(memory)
        user32.ReleaseDC(None, screen)
    bgra = buffer.raw
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = bgra[2::4], bgra[1::4], bgra[0::4]
    return bytes(rgb)


def clipboard_text() -> str | None:
    for _ in range(20):
        if user32.OpenClipboard(None):
            break
        time.sleep(0.05)
    else:
        return None
    try:
        handle = user32.GetClipboardData(CF_UNICODETEXT)
        if not handle:
            return None
        pointer = kernel32.GlobalLock(handle)
        try:
            return ctypes.wstring_at(pointer)
        finally:
            kernel32.GlobalUnlock(handle)
    finally:
        user32.CloseClipboard()


def set_clipboard_text(text: str) -> None:
    data = text.encode("utf-16-le") + b"\0\0"
    handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
    pointer: Any = kernel32.GlobalLock(handle)
    ctypes.memmove(pointer, data, len(data))
    kernel32.GlobalUnlock(handle)
    for _ in range(20):
        if user32.OpenClipboard(None):
            break
        time.sleep(0.05)
    else:
        message = "the clipboard stayed open in another program"
        raise OSError(message)
    try:
        user32.EmptyClipboard()
        if not user32.SetClipboardData(CF_UNICODETEXT, handle):
            message = f"SetClipboardData failed (error {last_error()})"
            raise OSError(message)
    finally:
        user32.CloseClipboard()
