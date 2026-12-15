"""Shared pieces of the window end-to-end scripts: start an example with a control socket and talk JSON-RPC to it.

Import with `sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))` (the scripts run with `python3 -I`).
"""

import json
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


def settled(call: Call, quiet: float) -> dict[str, Any]:
    """The window counters once they have not changed for `quiet` seconds."""
    last, since = call("window"), time.time()
    while time.time() - since < quiet:
        time.sleep(0.05)
        now = call("window")
        if now != last:
            last, since = now, time.time()
    return last


def launch(binary: str, work: str, name: str, arguments: Sequence[str] = ()) -> tuple[subprocess.Popen[bytes], Call]:
    """Starts `binary --gui --control SOCKET ...` and returns the process and `call(method, params=None) -> result`."""
    Path(work).mkdir(parents=True, exist_ok=True)
    socket_path = str(Path(work, f"{name}.sock"))
    Path(socket_path).unlink(missing_ok=True)
    log = Path(work, f"{name}.log").open("w")  # noqa: SIM115 - stays open for the process lifetime
    process = subprocess.Popen(
        [binary, "--gui", "--control", socket_path, *arguments], stdout=log, stderr=subprocess.STDOUT
    )
    wait(lambda: Path(socket_path).exists() or process.poll() is not None, "the control socket", timeout=20.0)
    if process.poll() is not None:
        fail(f"{name} exited, see {log.name}")
    connection = socket.socket(socket.AF_UNIX)
    connection.connect(socket_path)
    reader = connection.makefile("r")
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

    return process, call


def stop(process: Any) -> None:
    process.terminate()
    process.wait(timeout=10)
