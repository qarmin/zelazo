"""Shared pieces of the window end-to-end scripts: start an example with a control socket and talk JSON-RPC to it.

Import with `sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))` (the scripts run with `python3 -I`).
"""

import json
import os
import socket
import subprocess
import sys
import time
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any, NoReturn

type Node = dict[str, Any]
type Call = Callable[..., Any]


def fail(message: str) -> NoReturn:
    print(f"FAILED: {message}")
    sys.exit(1)


def wait(condition: Callable[..., Any], what: str, timeout: float = 15.0) -> None:
    deadline = time.time() + timeout
    while not condition():
        if time.time() > deadline:
            fail(f"timed out waiting for {what}")
        time.sleep(0.05)


def find_node(call: Call, key: str) -> Node | None:
    return next((n for n in call("tree")["nodes"] if n["key"] == key), None)


def node(call: Call, key: str) -> Node:
    found = find_node(call, key)
    if found is None:
        fail(f"no node {key} in the tree")
    return found


def settled(call: Call, quiet: float, timeout: float = 15.0) -> dict[str, Any]:
    """The window counters once they have not changed for `quiet` seconds; a window that never rests (a spinner on
    screen, unless the application runs with `--still`) fails the check instead of hanging it."""
    last, since = call("window"), time.time()
    deadline = since + timeout
    while time.time() - since < quiet:
        if time.time() > deadline:
            fail(f"the window still drew new frames after {timeout} seconds")
        time.sleep(0.05)
        now = call("window")
        if now != last:
            last, since = now, time.time()
    return last


def connect(work: str, name: str, process: subprocess.Popen[bytes], log: Path) -> socket.socket:
    """The control connection of a process started with `--control`: a Unix socket in `work`, or on Windows, which has
    no Unix sockets in Python, the loopback port the process chose and printed as `control: 127.0.0.1:N`."""
    if os.name != "nt":
        socket_path = str(Path(work, f"{name}.sock"))
        wait(lambda: Path(socket_path).exists() or process.poll() is not None, "the control socket", timeout=20.0)
        if process.poll() is not None:
            fail(f"{name} exited, see {log}")
        connection = socket.socket(socket.AF_UNIX)
        connection.connect(socket_path)
        return connection
    address: list[str] = []

    def announced() -> bool:
        for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("control: "):
                address.append(line.removeprefix("control: ").strip())
                return True
        return process.poll() is not None

    wait(announced, "the control port", timeout=20.0)
    if not address:
        fail(f"{name} exited, see {log}")
    host, port = address[0].rsplit(":", 1)
    connection = socket.create_connection((host, int(port)))
    connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    return connection


def control_argument(work: str, name: str) -> str:
    """What `--control` takes for `connect`: a socket path, or a free loopback port on Windows."""
    if os.name == "nt":
        return "127.0.0.1:0"
    socket_path = Path(work, f"{name}.sock")
    socket_path.unlink(missing_ok=True)
    return str(socket_path)


def caller(connection: socket.socket) -> Call:
    """`call(method, params=None) -> result` over one control connection; an error answer fails the script."""
    reader = connection.makefile("r", encoding="utf-8")
    counter = [0]

    def call(method: str, params: Any = None) -> dict:
        counter[0] += 1
        request = {"jsonrpc": "2.0", "id": counter[0], "method": method}
        if params is not None:
            request["params"] = params
        connection.sendall((json.dumps(request) + "\n").encode())
        answer = json.loads(reader.readline())
        if "error" in answer:
            fail(f"{method} {params}: {answer['error']}")
        return answer["result"]

    return call


def launch(binary: str, work: str, name: str, arguments: Sequence[str] = ()) -> tuple[subprocess.Popen[bytes], Call]:
    """Starts `binary --gui --control ENDPOINT ...` and returns the process and `call(method, params=None) -> result`."""
    Path(work).mkdir(parents=True, exist_ok=True)
    log_path = Path(work, f"{name}.log")
    log = log_path.open("w")
    process = subprocess.Popen(
        [binary, "--gui", "--control", control_argument(work, name), *arguments], stdout=log, stderr=subprocess.STDOUT
    )
    return process, caller(connect(work, name, process, log_path))


def stop(process: Any) -> None:
    process.terminate()
    process.wait(timeout=10)
