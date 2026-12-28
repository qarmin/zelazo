"""The file chooser of `zelazo_app::FileDialog` on the Windows desktop: `file_dialog_probe` shows it, window messages
answer it (never the user's mouse or keyboard, so the desktop stays usable), and the printed paths must be the ones chosen: a Polish file name opened, two files at once, a new file
saved, the starting folder picked, and a cancel that chooses nothing.

usage: python -I tools/windows_dialog_e2e.py FILE_DIALOG_PROBE_EXE WORK_DIR
"""

import io
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import win32
from live import fail, wait

DIALOG_CLASS = "#32770"
CHOOSER_WITHIN = 20.0
ANSWER_WITHIN = 10.0
BUTTONS = {"ok": win32.IDOK, "cancel": win32.IDCANCEL}
NAMES = ("zażółć gęślą.txt", "b.txt")


def kill_tree(process: subprocess.Popen[bytes]) -> None:
    """The probe and the powershell.exe it started: a chooser left open would wait for the user for ever."""
    subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True, check=False)


def answer(probe: str, mode: str, directory: Path, actions: list[tuple[str, str]]) -> list[str]:
    """Shows the chooser in `mode` and answers it by window messages, never with the user's mouse or keyboard:
    `("name", text)` fills the file name field, `("ok", "")` and `("cancel", "")` press those buttons. Returns the
    printed paths."""
    title = f"zelazo {mode} test"
    before = {window.hwnd for window in win32.windows_titled("", DIALOG_CLASS)}
    process = subprocess.Popen([probe, mode, title, str(directory)], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        found: list[win32.Window] = []

        def shown() -> bool:
            # The folder chooser's title is the system's own, in its language: the new dialog is the one.
            new = [w for w in win32.windows_titled("", DIALOG_CLASS) if w.hwnd not in before]
            ready = [w for w in new if mode == "directory" or (w.title() == title and w.file_name_field() is not None)]
            found.extend(ready[:1])
            return bool(ready) or process.poll() is not None

        started = time.time()
        wait(shown, f"the {mode} chooser", timeout=CHOOSER_WITHIN)
        if not found:
            fail(f"{mode}: the probe ended before a chooser appeared: {process.communicate()}")
        took = time.time() - started
        dialog = found[0]
        time.sleep(0.3)
        for action, text in actions:
            if action == "name" and not dialog.set_file_name(text):
                fail(f"{mode}: the chooser has no file name field")
            elif action in BUTTONS:
                dialog.command(BUTTONS[action])
        out, err = process.communicate(timeout=ANSWER_WITHIN)
    except BaseException:
        kill_tree(process)
        raise
    if process.returncode != 0:
        fail(f"{mode}: the probe ended with {process.returncode}: {err.decode(errors='replace')}")
    print(f"       {mode}: the chooser appeared after {took:.1f} s")
    return out.decode("utf-8").splitlines()


def powershell_children(process: subprocess.Popen[bytes]) -> list[int]:
    query = (
        f"(Get-CimInstance Win32_Process -Filter 'ParentProcessId={process.pid} AND Name=\"powershell.exe\"').ProcessId"
    )
    answered = subprocess.run(["powershell.exe", "-NoProfile", "-Command", query], capture_output=True, check=True)
    return [int(pid) for pid in answered.stdout.split()]


def killed(probe: str, directory: Path) -> None:
    """An application that is killed takes its open chooser with it: nobody is left to answer it."""
    title = "zelazo killed test"
    process = subprocess.Popen([probe, "open", title, str(directory)], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        wait(lambda: bool(win32.windows_titled(title, DIALOG_CLASS)), "the chooser to kill", timeout=CHOOSER_WITHIN)
        children = powershell_children(process)
        if not children:
            fail("killed: the probe has no powershell.exe under it")
    except BaseException:
        kill_tree(process)
        raise
    process.kill()
    process.communicate()
    try:
        wait(
            lambda: not win32.windows_titled(title, DIALOG_CLASS), "the chooser to go with its application", timeout=5.0
        )
    except BaseException:
        for pid in children:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(pid)], capture_output=True, check=False)
        raise


def main() -> None:
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8")
    probe, work = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]).resolve()
    work.mkdir(parents=True, exist_ok=True)
    for name in NAMES:
        (work / name).write_text("x", encoding="utf-8")
    saved = work / "nowy plik.txt"
    saved.unlink(missing_ok=True)

    chosen = answer(probe, "open", work, [("name", NAMES[0]), ("ok", "")])
    if chosen != [str(work / NAMES[0])]:
        fail(f"open: chose {chosen}, expected {work / NAMES[0]}")
    print("ok     open: a Polish file name comes back as typed")

    chosen = answer(probe, "multiple", work, [("name", f'"{NAMES[0]}" "{NAMES[1]}"'), ("ok", "")])
    if sorted(chosen) != sorted(str(work / name) for name in NAMES):
        fail(f"multiple: chose {chosen}")
    print("ok     multiple: both files come back")

    chosen = answer(probe, "save", work, [("name", saved.name), ("ok", "")])
    if chosen != [str(saved)]:
        fail(f"save: chose {chosen}, expected {saved}")
    print("ok     save: the new file's path comes back")

    chosen = answer(probe, "directory", work, [("ok", "")])
    if chosen != [str(work)]:
        fail(f"directory: chose {chosen}, expected the starting folder {work}")
    print("ok     directory: the starting folder is chosen")

    chosen = answer(probe, "open", work, [("cancel", "")])
    if chosen:
        fail(f"cancel: chose {chosen}")
    print("ok     cancel: nothing chosen, exit code 0")

    killed(probe, work)
    print("ok     killed: the chooser closes with its application")
    print("windows dialog e2e passed")


if __name__ == "__main__":
    main()
