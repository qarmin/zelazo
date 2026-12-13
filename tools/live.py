"""Shared pieces of the window end-to-end scripts: start an example with a control socket and talk JSON-RPC to it.

Import with `sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))` (the scripts run with `python3 -I`).
"""

import json
import os
import socket
import subprocess
import sys
import time


def fail(message):
    print(f"FAILED: {message}")
    sys.exit(1)


def wait(condition, what, timeout=15.0):
    deadline = time.time() + timeout
    while not condition():
        if time.time() > deadline:
            fail(f"timed out waiting for {what}")
        time.sleep(0.05)


def launch(binary, work, name, arguments=()):
    """Starts `binary --gui --control SOCKET ...` and returns the process and `call(method, params=None) -> result`."""
    os.makedirs(work, exist_ok=True)
    socket_path = os.path.join(work, f"{name}.sock")
    if os.path.exists(socket_path):
        os.remove(socket_path)
    log = open(os.path.join(work, f"{name}.log"), "w")
    process = subprocess.Popen(
        [binary, "--gui", "--control", socket_path, *arguments], stdout=log, stderr=subprocess.STDOUT
    )
    wait(lambda: os.path.exists(socket_path) or process.poll() is not None, "the control socket", timeout=20.0)
    if process.poll() is not None:
        fail(f"{name} exited, see {log.name}")
    connection = socket.socket(socket.AF_UNIX)
    connection.connect(socket_path)
    reader = connection.makefile("r")
    counter = [0]

    def call(method, params=None):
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


def stop(process):
    process.terminate()
    process.wait(timeout=10)
