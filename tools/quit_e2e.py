"""End-to-end check of quitting while a task still runs: the window has to leave the screen at once, and the process has
to wait for the task (it may be writing a file).

usage: quit_e2e.py QUIT_PROBE_BINARY   (DISPLAY must point at an X server)
"""

import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from live import fail, wait

TITLE = "zelazo quit probe"
GONE_WITHIN = 4.0


def windows() -> list[str]:
    found = subprocess.run(["xdotool", "search", "--name", TITLE], capture_output=True, text=True, check=False)
    return found.stdout.split()


def main(binary: str) -> None:
    process = subprocess.Popen([binary])
    try:
        wait(lambda: bool(windows()), "the window")
        wait(lambda: not windows(), "the window to go although a task still runs", timeout=GONE_WITHIN)
        if process.poll() is not None:
            fail("the process did not wait for its task")
        if process.wait(timeout=20) != 0:
            fail(f"the process ended with {process.returncode}")
    finally:
        if process.poll() is None:
            process.kill()
    print("quit OK: the window went before the task was done, the process after it")


if __name__ == "__main__":
    main(sys.argv[1])
