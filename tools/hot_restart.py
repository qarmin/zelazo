"""Hot reload level 2: runs an example in a window, rebuilds it whenever a source changes, and restarts it in the
state it had. The state travels as the application's message log: `record` over the control socket before the old
process stops, `replay` into the new one, then the UI state (focus, carets, scroll offsets) with `ui`. A build that
fails leaves the running window alone. Applications without replay (their messages are not serializable) restart
fresh.

usage: hot_restart.py EXAMPLE [ARGS...]   (from the repository root; ARGS go to the example, after --gui --control)
"""

import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

MIN_ARGC = 2

ROOT = str(Path(__file__).resolve().parents[1])
WATCHED = ("src", "themes", "locales", "fonts")


def say(message: str) -> None:
    print(f"[hot] {time.strftime('%H:%M:%S')} {message}", flush=True)


def newest_change(example: str) -> float:
    """The latest modification time of a source the example is built from."""
    roots = [
        str(Path(ROOT, "crates", name)) for name in [entry.name for entry in Path(str(Path(ROOT, "crates"))).iterdir()]
    ]
    roots.append(str(Path(ROOT, "examples", example)))
    newest = 0.0
    for root in roots:
        for part in WATCHED:
            for folder, _, files in os.walk(str(Path(root, part))):
                for name in files:
                    newest = max(newest, Path(folder, name).stat().st_mtime)
    return newest


class Running:
    def __init__(self, binary: str, socket_path: str, args: Any) -> None:
        Path(socket_path).unlink(missing_ok=True)
        self.process = subprocess.Popen([binary, "--gui", "--control", socket_path, *args])
        self.socket_path = socket_path
        deadline = time.time() + 30
        while not Path(socket_path).exists():
            if self.process.poll() is not None or time.time() > deadline:
                message = "the example did not start"
                raise RuntimeError(message)
            time.sleep(0.05)

    def call(self, method: str, params: Any = None) -> Any:
        """One request on a connection of its own: the socket serves one client at a time, and the person using
        hot reload may want to drive the window from the protocol too."""
        request = {"jsonrpc": "2.0", "id": 1, "method": method}
        if params is not None:
            request["params"] = params
        with socket.socket(socket.AF_UNIX) as connection:
            connection.connect(self.socket_path)
            connection.sendall((json.dumps(request) + "\n").encode())
            return json.loads(connection.makefile("r").readline())

    def stop(self) -> None:
        self.process.terminate()
        self.process.wait(timeout=10)


def main(example: str, args: list[str]) -> int | None:
    os.chdir(ROOT)
    socket_path = str(Path(ROOT, "tmp", "hot", f"{example}.sock"))
    Path(socket_path).parent.mkdir(parents=True, exist_ok=True)
    binary = str(Path(ROOT, "target", "debug", example))
    build = ["cargo", "build", "-q", "-p", f"zelazo-example-{example}"]
    if subprocess.run(build, check=False).returncode != 0:
        say("the first build failed")
        return 1
    running = Running(binary, socket_path, args)
    say(f"started pid {running.process.pid}; edit a source to rebuild and restart")
    seen = newest_change(example)
    while True:
        time.sleep(0.5)
        if running.process.poll() is not None:
            say("the window was closed")
            return 0
        changed = newest_change(example)
        if changed <= seen:
            continue
        seen = changed
        started = time.time()
        say("a source changed, building")
        if subprocess.run(build, check=False).returncode != 0:
            say("the build failed; the running window stays")
            continue
        log = running.call("record").get("result")
        ui = running.call("ui").get("result")
        running.stop()
        running = Running(binary, socket_path, args)
        if log is not None:
            replayed = running.call("replay", {"log": log})
            applied = (replayed.get("result") or {}).get("applied", 0)
            # After the replay, which starts the UI state over: focus, carets and scroll offsets come back last.
            if ui is not None:
                running.call("ui", {"set": ui})
            say(
                f"restarted pid {running.process.pid} with {applied} messages replayed in {time.time() - started:.1f} s"
            )
        else:
            say(f"restarted pid {running.process.pid} fresh (no replay) in {time.time() - started:.1f} s")


if __name__ == "__main__":
    if len(sys.argv) < MIN_ARGC:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(sys.argv[1], sys.argv[2:]))
