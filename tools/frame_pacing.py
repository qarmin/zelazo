"""How smoothly a real window shows an animation: the frames it presented while one ran, from the `frames` of the
zelazo control protocol's `window` method; python3 standard library only.

usage: frame_pacing.py (--socket PATH|127.0.0.1:PORT | --run BINARY [ARG...] --) [--input JSON] [--ms 600] [--repeat 1]
                       [--json FILE]

--socket talks to a window already open with `--control PATH` (or a loopback port); --run starts
`BINARY --gui --control <temp> ARG...` (a free loopback port where Python has no Unix sockets: Windows) and closes it
after. --input is the `input` of the protocol that starts the animation (nothing: what the screen does
by itself), --ms how long to watch after it. Every repeat prints one line, then the late frames (more than one and a
half median intervals after the one before) with where their time went:

    click 1: 8 frames in 106 ms, interval median 15.7 ms, slowest 16.6 ms, 0 late
      drawn for: transition fading 7, message Toggle (event) 1, pointer 1
    click 2: 7 frames in 107 ms, interval median 17.0 ms, slowest 28.5 ms, 1 late
      late at 56 ms: 28.5 ms after the one before (view 0.0, layout 0.1, scene 0.1, raster 0.0, paint 0.6, present 1.4)

Under the first line stands what the frames were drawn for and how many of them (`FrameCauses` of zelazo-test), so a
window that should be idle says what keeps it busy: `--ms 2000` without `--input`.

Small stages under a late frame mean the time went elsewhere (a request that blocked the loop, the compositor, the
GPU: `gpu` is there with ZELAZO_GPU_TIME=1).

The exit code is 1 when a repeat had a late frame, so it can guard a device run.
"""

import json
import re
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

# The most frequent causes of the frames named under a run.
SHOWN_CAUSES = 5
PORT = re.compile(r"(\d+\.\d+\.\d+\.\d+):(\d+)")


def free_endpoint() -> str:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return f"127.0.0.1:{probe.getsockname()[1]}"


def connect(path: str) -> Any:
    port = PORT.fullmatch(path)
    for _ in range(300):
        try:
            if port:
                connection = socket.create_connection((port.group(1), int(port.group(2))))
                connection.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            else:
                connection = socket.socket(socket.AF_UNIX)  # pyrefly: ignore[missing-attribute]
                connection.connect(path)
        except OSError:
            time.sleep(0.1)
        else:
            return connection
    msg = f"no control socket at {path}"
    raise SystemExit(msg)


class Control:
    def __init__(self, path: str) -> None:
        self.connection = connect(path)
        self.reader = self.connection.makefile("rb")
        self.number = 0

    def ask(self, method: str, params: Any = None) -> Any:
        self.number += 1
        request = {"jsonrpc": "2.0", "id": self.number, "method": method, "params": params or {}}
        self.connection.sendall((json.dumps(request) + "\n").encode())
        answer = json.loads(self.reader.readline())
        if answer.get("error"):
            msg = f"{method}: {answer['error']}"
            raise SystemExit(msg)
        return answer["result"]

    def frames(self) -> Any:
        return self.ask("window", {"frames": True})["frames"]


def ms(us: float) -> str:
    return "-" if us is None else f"{us / 1000:.1f}"


def describe(label: str, pacing: Any) -> list[str]:
    records = pacing["records"]
    span = records[-1]["at_ms"] - records[0]["at_ms"] if records else 0
    lines = [
        (
            f"{label}: {pacing['frames']} frames in {span} ms, interval median {ms(pacing['median_interval_us'])} ms, "
            f"slowest {ms(pacing['slowest_interval_us'])} ms, {pacing['late_frames']} late"
        )
    ]
    if pacing["causes"]:
        often = sorted(pacing["causes"].items(), key=lambda cause: (-cause[1], cause[0]))[:SHOWN_CAUSES]
        lines.append("  drawn for: " + ", ".join(f"{cause} {frames}" for cause, frames in often))
    median = pacing["median_interval_us"]
    start = records[0]["at_ms"] if records else 0
    for record in records:
        interval = record["interval_us"]
        if record.get("after_idle") or median is None or interval is None or interval * 2 <= median * 3:
            continue
        stages = record["stages"]
        gpu = f", gpu {ms(record['gpu_us'])}" if record.get("gpu_us") is not None else ""
        lines.append(
            f"  late at {record['at_ms'] - start} ms: {ms(interval)} ms after the one before (view "
            f"{ms(stages['view_us'])}, layout {ms(stages['layout_us'])}, scene {ms(stages['scene_us'])}, "
            f"raster {ms(stages['raster_us'])}, paint {ms(record['paint_us'])}, "
            f"present {ms(record['present_us'])}{gpu})"
        )
    return lines


def watch(control: Control, start_input: Any, watch_ms: int, repeat: int, label: str) -> list[Any]:
    runs = []
    for number in range(1, repeat + 1):
        time.sleep(0.3)
        control.frames()
        if start_input:
            control.ask("input", start_input)
        time.sleep(watch_ms / 1000)
        pacing = control.frames()
        runs.append(pacing)
        print("\n".join(describe(f"{label} {number}", pacing)))
    return runs


def parse_arguments(argv: list[str]) -> tuple[dict[str, str | None], dict[str, str], list[str] | None]:
    options: dict[str, str | None] = {"--input": None, "--json": None, "--socket": None}
    counts = {"--ms": "600", "--repeat": "1"}
    run = None
    rest = iter(argv)
    for arg in rest:
        if arg == "--run":
            run = []
            for part in rest:
                if part == "--":
                    break
                run.append(part)
        elif arg in options or arg in counts:
            value = next(rest, None)
            if value is None:
                raise SystemExit(__doc__)
            if arg in counts:
                counts[arg] = value
            else:
                options[arg] = value
        else:
            raise SystemExit(__doc__)
    return options, counts, run


def main(argv: list[str]) -> int:
    options, counts, run = parse_arguments(argv)
    if (run is None) == (options["--socket"] is None) or run == []:
        raise SystemExit(__doc__)
    start_input = json.loads(options["--input"]) if options["--input"] else None
    label = start_input.get("action", "input") if start_input else "by itself"
    process = None
    directory = tempfile.mkdtemp(prefix="frame-pacing-")
    socket_option = options["--socket"]
    if run is None:
        path = socket_option
    elif hasattr(socket, "AF_UNIX"):
        path = str(Path(directory, "control.sock"))
    else:
        path = free_endpoint()
    if path is None:
        raise SystemExit(__doc__)
    if run is not None:
        log = Path(directory, "app.log").open("w")  # noqa: SIM115 - stays open for the process lifetime
        # Windows' CreateProcess does not find a relative path written with forward slashes.
        binary = str(Path(run[0]).resolve()) if Path(run[0]).exists() else run[0]
        process = subprocess.Popen([binary, "--gui", "--control", path, *run[1:]], stdout=log, stderr=subprocess.STDOUT)
    try:
        control = Control(path)
        runs = watch(control, start_input, int(counts["--ms"]), int(counts["--repeat"]), label)
    finally:
        if process is not None:
            process.terminate()
            process.wait(timeout=10)
    if options["--json"]:
        with Path(options["--json"]).open("w") as file:
            json.dump({"format": 1, "input": start_input, "ms": int(counts["--ms"]), "runs": runs}, file, indent=1)
    return 1 if any(pacing["late_frames"] for pacing in runs) else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
