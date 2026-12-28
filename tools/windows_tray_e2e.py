"""The desktop services of a window on Windows, on the `background_job` example: the icon in the tray and its real menu, the
window hidden there instead of closed and shown again, progress and a badge on the taskbar's button, and the notification at the
end of the job. The icon is clicked with the mouse and its menu driven by the keyboard, so both are taken for some seconds.

usage: python -I tools/windows_tray_e2e.py BACKGROUND_JOB_EXE WORK_DIR
"""

import ctypes
import subprocess
import sys
import time
from collections.abc import Callable
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live
import win32
import windows_icons as icons
from live import fail, wait

NAME = "zelazo background job"
TRAY_CLASS, NOTIFICATION_CLASS, MENU_CLASS = "tray_icon_app", "zelazo_notification", "#32768"
MN_GETHMENU = 0x1E1
# `tray-icon` numbers its icons and their names from one counter.
ICON_NUMBERS = range(1, 5)
MF_BYPOSITION = 0x400
HWND_MESSAGE = ctypes.c_void_p(-3)
JOB_TAKES = 10.0
QUIET = 1.0
S_OK = 0
GA_ROOT = 2
MOVES = 20
ICON_PLACES = ("Shell_TrayWnd", "Shell_SecondaryTrayWnd", "TopLevelWindowForOverflowXamlIsland")
HKEY_CURRENT_USER, RRF_RT_REG_DWORD = 0x80000001, 0x10

shell32 = win32.library("shell32")
advapi32 = win32.library("advapi32")
user32 = win32.user32
user32.WindowFromPoint.argtypes = (wintypes.POINT,)
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.GetMenuStringW.argtypes = (ctypes.c_void_p, wintypes.UINT, wintypes.LPWSTR, ctypes.c_int, wintypes.UINT)
user32.GetMenuItemCount.argtypes = (ctypes.c_void_p,)


class IconIdentifier(ctypes.Structure):
    _fields_ = (
        ("cbSize", wintypes.DWORD),
        ("hWnd", wintypes.HWND),
        ("uID", wintypes.UINT),
        ("guidItem", ctypes.c_byte * 16),
    )


def icon_place(hwnd: int) -> tuple[int, int] | None:
    """The middle of this window's icon on the screen; nowhere while it is among the hidden ones, for
    which Explorer names no place, one outside the screen or the one it had when their list was last open."""
    rect = wintypes.RECT()
    for number in ICON_NUMBERS:
        icon = IconIdentifier(ctypes.sizeof(IconIdentifier), hwnd, number)
        if shell32.Shell_NotifyIconGetRect(ctypes.byref(icon), ctypes.byref(rect)) == S_OK:
            x, y = (rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2
            under = user32.WindowFromPoint(wintypes.POINT(x, y))
            there = under and win32.Window(user32.GetAncestor(under, GA_ROOT)).class_name() in ICON_PLACES
            return (x, y) if there else None
    return None


def resting(place: Callable[[], tuple[int, int] | None]) -> tuple[int, int]:
    """Where the icon stays: the list slides open, and moves when the icon of a notification comes or goes."""
    last = place()
    for _ in range(MOVES):
        time.sleep(0.4)
        now = place()
        if now is not None and now == last:
            return now
        last = now
    return fail("the icon of the tray does not come to rest")


def windows_of(pid: int, class_name: str, parent: ctypes.c_void_p | None = None) -> list[int]:
    found, after = [], None
    while after := user32.FindWindowExW(parent, after, class_name, None):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(after, ctypes.byref(owner))
        if owner.value == pid:
            found.append(after)
    return found


class Job:
    def __init__(self, binary: str, work: Path) -> None:
        work.mkdir(parents=True, exist_ok=True)
        self.log_path = work / "background_job.log"
        with self.log_path.open("w") as log:
            self.process = subprocess.Popen(
                [binary, "--gui", "--control", "127.0.0.1:0"], stdout=log, stderr=subprocess.STDOUT
            )
        self.call = live.caller(live.connect(str(work), "background_job", self.process, self.log_path))
        wait(lambda: self.call("window")["presented_frames"] >= 1, "the first frame", timeout=30.0)
        wait(lambda: win32.Window.find(NAME) is not None, "the window")
        self.window = win32.Window(user32.FindWindowW(None, NAME))

    def visible(self) -> bool:
        return bool(user32.IsWindowVisible(self.window.hwnd))

    def status(self) -> str:
        return live.node(self.call, "status").get("text") or ""

    def tray_window(self) -> int:
        found = windows_of(self.process.pid, TRAY_CLASS)
        if len(found) != 1:
            fail(f"{len(found)} tray icons instead of one, see {self.log_path}")
        return found[0]

    def icon(self) -> tuple[int, int]:
        """Where the icon can be clicked, the hidden icons opened (Windows+B, Enter) when it is one of them."""
        hwnd = self.tray_window()
        if icon_place(hwnd) is None:
            win32.chord("windows", "b")
            time.sleep(0.5)
            win32.chord("enter")
            wait(lambda: icon_place(hwnd) is not None, "the icon among the hidden ones of the tray")
        return resting(lambda: icon_place(hwnd))

    def pick(self, label: str) -> list[str]:
        """Opens the icon's menu and chooses the item with this label by the arrows and Enter; returns the menu."""
        win32.context_click(*self.icon())
        wait(lambda: windows_of(self.process.pid, MENU_CLASS), "the menu of the tray")
        menu = user32.SendMessageW(windows_of(self.process.pid, MENU_CLASS)[0], MN_GETHMENU, 0, 0)
        labels = []
        for position in range(user32.GetMenuItemCount(menu)):
            text = ctypes.create_unicode_buffer(64)
            user32.GetMenuStringW(menu, position, text, len(text), MF_BYPOSITION)
            labels.append(text.value)
        # The arrows pass over separators.
        for _ in range([text for text in labels if text].index(label) + 1):
            win32.chord("down")
        win32.chord("enter")
        wait(lambda: not windows_of(self.process.pid, MENU_CLASS), "the menu to close")
        return labels


def check_hidden_in_tray(job: Job) -> None:
    job.window.close()
    wait(lambda: not job.visible(), "the window to hide when it is closed")
    frames = job.call("window")["presented_frames"]
    labels = job.pick("Start")
    if labels != ["Open", "Start", "", "Quit"]:
        fail(f"the menu of the tray is {labels}")
    time.sleep(QUIET)
    if not job.status().startswith("Working"):
        fail(f"the item Start did not start the job: {job.status()!r}")
    if job.call("window")["presented_frames"] != frames:
        fail("the hidden window went on drawing frames")
    print("ok     tray: the closed window hides without frames, its menu starts the job")


def notifications_are_on() -> bool:
    value, size = wintypes.DWORD(1), wintypes.DWORD(4)
    advapi32.RegGetValueW(
        ctypes.c_void_p(HKEY_CURRENT_USER),
        r"Software\Microsoft\Windows\CurrentVersion\PushNotifications",
        "ToastEnabled",
        RRF_RT_REG_DWORD,
        None,
        ctypes.byref(value),
        ctypes.byref(size),
    )
    return value.value != 0


def check_notification(job: Job) -> None:
    """Windows ends a notification at once for a user who turned them off; one it refused is a warning in the log."""
    if not notifications_are_on():
        wait(lambda: job.status() == "Nothing to do", "the end of the job", timeout=JOB_TAKES)
        print("skip   notification: this user turned them off in Windows, only a refusal would be seen")
        return

    def waiting() -> list[int]:
        return windows_of(job.process.pid, NOTIFICATION_CLASS, HWND_MESSAGE)

    wait(waiting, "the notification at the end of the job", timeout=JOB_TAKES)
    time.sleep(QUIET)
    if not waiting():
        fail("the notification was gone at once")
    print("ok     notification: Windows shows it")


def main() -> None:
    binary, work = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2])
    icons.executable_has(binary, NAME)
    job = Job(binary, work)
    try:
        check_hidden_in_tray(job)
        check_notification(job)
        win32.click(*job.icon())
        wait(job.visible, "the window after a click on the icon")
        before = job.call("window")["presented_frames"]
        job.call("tray", {"press": {"item": "tray-start"}})
        wait(lambda: job.call("window")["presented_frames"] > before, "frames of the window shown again")
        wait(lambda: job.status() == "Nothing to do", "the end of the second job", timeout=JOB_TAKES)
        print("ok     tray: a click on the icon shows the window, which draws again")
        icon = job.tray_window()
        job.pick("Quit")
        code = job.process.wait(timeout=15)
        if code != 0:
            fail(f"Quit ended the process with {code}")
        if user32.IsWindow(icon):
            fail("the tray icon outlived the application")
        print("ok     tray: Quit ends the application and takes the icon away")
    finally:
        job.process.kill()
    complaints = [line for line in job.log_path.read_text(encoding="utf-8").splitlines() if "WARN" in line.upper()]
    if complaints:
        fail(f"the application warned: {complaints}")
    print("ok     taskbar, sound: no refusal in the log")


if __name__ == "__main__":
    main()
