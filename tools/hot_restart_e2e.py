"""Hot reload level 2 end to end: settings starts through tools/hot_restart.py, the protocol moves it to the appearance
page and focuses a switch, a source is touched, and after the rebuild and restart the new process must show the same
page with the same focus. Linux runs it under xvfb-run (tools/test_window_xvfb.sh), Windows on the desktop.

usage: python -I tools/hot_restart_e2e.py
"""

import json
import re
import socket
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from live import fail, wait

ROOT = Path(__file__).resolve().parents[1]
TOUCHED = ROOT / "examples" / "settings" / "src" / "tr.rs"
CONTROL = re.compile(r"(started|restarted) pid \d+, control (\S+?)[,;]")
BUILD_WITHIN = 600.0


def call(control: str, method: str, params: Any = None) -> Any:
    request: dict[str, Any] = {"jsonrpc": "2.0", "id": 1, "method": method}
    if params is not None:
        request["params"] = params
    if re.fullmatch(r"[\d.]+:\d+", control):
        host, port = control.rsplit(":", 1)
        connection = socket.create_connection((host, int(port)))
    else:
        connection = socket.socket(socket.AF_UNIX)  # pyrefly: ignore[missing-attribute]
        connection.connect(control)
    with connection:
        connection.sendall((json.dumps(request) + "\n").encode())
        return json.loads(connection.makefile("r", encoding="utf-8").readline())["result"]


def control_of(log: Path, event: str) -> str | None:
    for match in CONTROL.finditer(log.read_text(encoding="utf-8", errors="replace")):
        if match.group(1) == event:
            return match.group(2)
    return None


def main() -> None:
    work = ROOT / "tmp" / "hot"
    work.mkdir(parents=True, exist_ok=True)
    log = work / "e2e.log"
    with log.open("w", encoding="utf-8") as output:
        hot = subprocess.Popen(
            [sys.executable, "-I", str(ROOT / "tools" / "hot_restart.py"), "settings"],
            stdout=output,
            stderr=subprocess.STDOUT,
            cwd=ROOT,
        )
    try:
        wait(lambda: control_of(log, "started") is not None, "settings to start", timeout=BUILD_WITHIN)
        control = control_of(log, "started") or ""
        call(control, "input", {"action": "click", "target": {"key": "nav-appearance"}})
        call(control, "input", {"action": "focus", "target": {"key": "compact"}})
        TOUCHED.touch()
        wait(lambda: control_of(log, "restarted") is not None, "the rebuild and restart", timeout=BUILD_WITHIN)
        control = control_of(log, "restarted") or ""
        nodes = call(control, "tree")["nodes"]
        if not any(node.get("key") == "appearance-title" for node in nodes):
            fail(f"the restarted window lost its page, see {log}")
        if call(control, "ui").get("focus") != "compact":
            fail(f"the restarted window lost its focus, see {log}")
        restarted = next(line for line in log.read_text(encoding="utf-8").splitlines() if "restarted pid" in line)
        print(f"ok     {restarted.split('] ', 1)[-1]}")
        print("hot restart e2e passed")
    finally:
        hot.terminate()
        hot.wait(timeout=10)
        # hot_restart.py ends with its window only when the window closes; a terminated script leaves the copy running.
        for copy in work.glob("settings/settings-*"):
            subprocess.run(
                ["taskkill", "/F", "/IM", copy.name] if sys.platform == "win32" else ["pkill", "-x", copy.name[:15]],
                capture_output=True,
                check=False,
            )
            time.sleep(0.5)
            copy.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
