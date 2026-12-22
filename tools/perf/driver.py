"""The driver of a scenario in the real window (docs/WORKFLOW.md, "Perf scenarios"): the application is started with a
control socket (`--control`) and `--capture DIR`, a scenario drives it through the JSON-RPC protocol of zelazo, every
request is timed into steps.tsv (the same columns as `zelazo::test::StepRecorder`), and what is being done goes to
stderr and to current.txt so that a stall is read from the last line. Import with `sys.path.insert(0, ...)` (the
scripts run with `python3 -I`)."""

import json
import socket
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

STEP_TIMEOUT_SECONDS = 120.0
CONNECT_SECONDS = 60.0
SLOW_STEP_SECONDS = 0.5
HEADER = "group\tphase\twall_us\tframes\tview_us\tlayout_us\tscene_us\traster_us\tok\n"
LAST_MESSAGES = 15

type Json = Any


class StuckError(Exception):
    pass


def log(text: str) -> None:
    print(f"[{time.strftime('%H:%M:%S')}] {text}", file=sys.stderr, flush=True)


class Window:
    def __init__(self, connection: socket.socket) -> None:
        connection.settimeout(STEP_TIMEOUT_SECONDS)
        self.reader = connection.makefile("r", encoding="utf-8")
        self.connection = connection
        self.counter = 0

    def call(self, method: str, params: dict[str, Any] | None = None) -> tuple[bool, Any]:
        self.counter += 1
        request: dict[str, Any] = {"jsonrpc": "2.0", "id": self.counter, "method": method}
        if params is not None:
            request["params"] = params
        self.connection.sendall((json.dumps(request) + "\n").encode())
        try:
            answer = json.loads(self.reader.readline())
        except TimeoutError as error:
            message = f"no answer to {method} {params} for {STEP_TIMEOUT_SECONDS} s"
            raise StuckError(message) from error
        return "error" not in answer, answer.get("result", answer.get("error"))


class Recorder:
    def __init__(self, window: Window, out: Path, phase_text: dict[str, str]) -> None:
        self.window = window
        self.file = (out / "steps.tsv").open("w")
        self.file.write(HEADER)
        self.phase_text = phase_text
        self.current = out / "current.txt"
        self.group = ""
        self.last = ""
        self.phase = ""
        self.phase_steps = 0
        self.phase_total = 0.0
        self.phase_max = 0.0

    def begin(self, phase: str) -> None:
        if phase == self.phase:
            return
        self.end()
        self.phase, self.phase_steps, self.phase_total, self.phase_max = phase, 0, 0.0, 0.0
        text = self.phase_text.get(phase, phase.replace("_", " "))
        log(f"{self.group}: {text} ...")
        self.current.write_text(f"{time.strftime('%H:%M:%S')} {self.group} / {phase}: {text}\n")

    def end(self) -> None:
        if self.phase and self.phase_steps:
            log(
                f"{self.group}:   {self.phase}: {self.phase_steps} steps, {self.phase_total * 1000:.0f} ms in total, "
                f"slowest {self.phase_max * 1000:.0f} ms"
            )

    def took(self, seconds: float) -> None:
        self.phase_steps += 1
        self.phase_total += seconds
        self.phase_max = max(self.phase_max, seconds)
        if seconds > SLOW_STEP_SECONDS:
            log(f"{self.group}:   SLOW {self.phase}: one step took {seconds * 1000:.0f} ms ({self.last})")

    def row(self, phase: str, seconds: float, *, ok: bool) -> None:
        self.file.write(f"{self.group}\t{phase}\t{int(seconds * 1e6)}\t1\t0\t0\t0\t0\t{int(ok)}\n")
        self.file.flush()

    def step(self, phase: str, method: str, params: dict[str, Any] | None = None) -> Json:
        self.begin(phase)
        self.last = f"{self.group} / {phase}: {method} {params}"
        started = time.perf_counter()
        ok, result = self.window.call(method, params)
        seconds = time.perf_counter() - started
        self.took(seconds)
        if not ok:
            log(f"{self.group} / {phase}: {method} {params} -> {result}")
        self.row(phase, seconds, ok=ok)
        return result

    def act(self, phase: str, action: str, **params: Json) -> Json:
        return self.step(phase, "input", {"action": action, **params})

    def click(self, phase: str, key: str) -> None:
        self.act(phase, "click", target={"key": key})

    def escape(self, phase: str) -> None:
        self.act(phase, "key", key="escape")

    def present(self, keys: list[str]) -> list[str]:
        """The keys among `keys` that are on screen now: a control that a screen does not have is not a failure."""
        ok, result = self.window.call("tree", {"visible": True})
        if not ok:
            return []
        shown = {node["key"] for node in result["nodes"]}
        return [key for key in keys if key in shown]

    def click_if_present(self, phase: str, key: str) -> bool:
        found = bool(self.present([key]))
        if found:
            self.click(phase, key)
        return found

    def wait_for(self, phase: str, done: Callable[[], bool], timeout_seconds: float, poll_seconds: float) -> bool:
        """Polls without blocking the event loop of the window, so that it keeps drawing frames while it works."""
        self.begin(phase)
        self.last = f"{self.group} / {phase}: polling"
        started = time.perf_counter()
        deadline = time.time() + timeout_seconds
        finished = False
        while time.time() < deadline:
            if done():
                finished = True
                break
            time.sleep(poll_seconds)
        seconds = time.perf_counter() - started
        self.took(seconds)
        self.row(phase, seconds, ok=finished)
        return finished


def connect(path: Path, process: subprocess.Popen[bytes]) -> socket.socket:
    deadline = time.time() + CONNECT_SECONDS
    while time.time() < deadline:
        if process.poll() is not None:
            sys.exit(f"the application exited with {process.returncode}")
        if path.exists():
            connection = socket.socket(socket.AF_UNIX)
            connection.connect(str(path))
            return connection
        time.sleep(0.1)
    sys.exit("the control socket never appeared")


def run(
    binary: str,
    out: Path,
    app_args: list[str],
    phase_text: dict[str, str],
    scenario: Callable[[Recorder], None],
) -> None:
    """Starts `binary app_args --control SOCKET --capture OUT/capture`, runs `scenario` and closes the window."""
    out.mkdir(parents=True, exist_ok=True)
    socket_path = out / "control.sock"
    socket_path.unlink(missing_ok=True)
    command = [binary, *app_args, "--control", str(socket_path), "--capture", str(out / "capture")]
    (out / "command.txt").write_text(" ".join(command) + "\n")
    log(f"command: {' '.join(command)}")
    log(f"application output: {out / 'app.log'}, its messages and frames: {out / 'capture'}")
    process = subprocess.Popen(command, stdout=(out / "app.log").open("w"), stderr=subprocess.STDOUT)
    rec: Recorder | None = None
    try:
        rec = Recorder(Window(connect(socket_path, process)), out, phase_text)
        scenario(rec)
        rec.end()
        rec.window.call("window", {"close": True})
        process.wait(timeout=30)
    except StuckError as error:
        log(f"STUCK, the last request was {rec.last if rec else ''}: {error}")
        if rec:
            log("what it was doing: " + rec.current.read_text().strip())
        messages = out / "capture" / "messages.tsv"
        if messages.exists():
            log("last messages of the application:\n" + "\n".join(messages.read_text().splitlines()[-LAST_MESSAGES:]))
        sys.exit(1)
    finally:
        if process.poll() is None:
            process.kill()
