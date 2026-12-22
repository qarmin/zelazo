"""Helpers of the browser tests (`web_test.py`, `web_test_gpu.py`): a static server for the built page, Chromium over the
DevTools protocol (standard library only: a small WebSocket client), the checks and the input events."""

import base64
import http.client
import http.server
import json
import os
import queue
import re
import shutil
import socket
import struct
import subprocess
import tempfile
import threading
import time
import urllib.parse
from collections.abc import Callable
from pathlib import Path
from typing import Any

PLAYWRIGHT_FOLDERS = [
    Path(folder)
    for folder in (
        os.environ.get("PLAYWRIGHT_BROWSERS_PATH"),
        "/opt/ms-playwright",
        str(Path.home() / ".cache" / "ms-playwright"),
    )
    if folder
]
PATH_BROWSERS = (
    "chrome-headless-shell",
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "chrome",
)
HEADLESS = "--headless=new"
MIME = {".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm"}
READY_TIMEOUT = 60.0
POLL = 0.1
LOCALHOST = "127.0.0.1"
OPCODE_TEXT = 0x1
OPCODE_CLOSE = 0x8
OPCODE_PING = 0x9
OPCODE_PONG = 0xA
LENGTH_16 = 126
LENGTH_64 = 127
SHORT_FRAME = 125
SHORT_ENOUGH = 0xFFFF
CONTROL_CODE = 17

failures: list[str] = []
shot_dir = Path()


class CheckError(Exception):
    """A step that cannot go on (a timeout, a browser that exited)."""


def configure(shots: str) -> None:
    global shot_dir  # noqa: PLW0603
    shot_dir = Path(shots)


def chrome_command() -> tuple[str, list[str]]:
    """The browser to drive and the flags it needs to run without a window: `ZELAZO_CHROME`, else a headless shell of
    Playwright (in `PLAYWRIGHT_BROWSERS_PATH`, `/opt/ms-playwright` or `~/.cache/ms-playwright`), else a Chromium or Chrome of the PATH."""
    override = os.environ.get("ZELAZO_CHROME")
    if override:
        return override, [] if "headless-shell" in override else [HEADLESS]
    for folder in PLAYWRIGHT_FOLDERS:
        for shell in sorted(
            folder.glob("chromium_headless_shell-*/chrome-headless-shell-linux64/chrome-headless-shell")
        ):
            return str(shell), []
        for full in sorted(folder.glob("chromium-*/chrome-linux*/chrome")):
            return str(full), [HEADLESS]
    for name in PATH_BROWSERS:
        found = shutil.which(name)
        if found:
            return found, [] if "headless-shell" in name else [HEADLESS]
    message = f"no Chromium found: install one, or set ZELAZO_CHROME (looked in {', '.join(map(str, PLAYWRIGHT_FOLDERS))} and for {', '.join(PATH_BROWSERS)} on the PATH)"
    raise CheckError(message)


def serve(page_dir: str) -> http.server.ThreadingHTTPServer:
    """Serves `page_dir` on a free loopback port, in a thread."""
    root = Path(page_dir).resolve()

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            path = urllib.parse.urlsplit(self.path).path
            file = (root / ("index.html" if path == "/" else path.lstrip("/"))).resolve()
            if root not in file.parents or not file.is_file():
                self.send_error(404)
                return
            body = file.read_bytes()
            self.send_response(200)
            self.send_header("content-type", MIME.get(file.suffix, "application/octet-stream"))
            self.send_header("content-length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002, ARG002
            return

    server = http.server.ThreadingHTTPServer((LOCALHOST, 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


class Socket:
    """A WebSocket client: text messages only, which is all DevTools speaks."""

    def __init__(self, url: str) -> None:
        parts = urllib.parse.urlsplit(url)
        self.sock = socket.create_connection((parts.hostname or LOCALHOST, parts.port or 80))
        key = base64.b64encode(os.urandom(16)).decode()
        request = (
            f"GET {parts.path} HTTP/1.1\r\nHost: {parts.netloc}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(request.encode())
        self.buffer = b""
        head = self._until(b"\r\n\r\n")
        if b" 101 " not in head.split(b"\r\n", 1)[0]:
            message = f"WebSocket refused: {head!r}"
            raise CheckError(message)
        self.lock = threading.Lock()

    def _until(self, marker: bytes) -> bytes:
        while marker not in self.buffer:
            self.buffer += self._read()
        head, _, self.buffer = self.buffer.partition(marker)
        return head

    def _read(self) -> bytes:
        data = self.sock.recv(65536)
        if not data:
            message = "the connection closed"
            raise CheckError(message)
        return data

    def _take(self, count: int) -> bytes:
        while len(self.buffer) < count:
            self.buffer += self._read()
        taken, self.buffer = self.buffer[:count], self.buffer[count:]
        return taken

    def send(self, text: str) -> None:
        payload = text.encode()
        header = bytes([0x80 | OPCODE_TEXT])
        size = len(payload)
        if size <= SHORT_FRAME:
            header += bytes([0x80 | size])
        elif size <= SHORT_ENOUGH:
            header += bytes([0x80 | LENGTH_16]) + struct.pack(">H", size)
        else:
            header += bytes([0x80 | LENGTH_64]) + struct.pack(">Q", size)
        mask = os.urandom(4)
        masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
        with self.lock:
            self.sock.sendall(header + mask + masked)

    def receive(self) -> str:
        message = b""
        while True:
            first, second = self._take(2)
            size = second & 0x7F
            if size == LENGTH_16:
                (size,) = struct.unpack(">H", self._take(2))
            elif size == LENGTH_64:
                (size,) = struct.unpack(">Q", self._take(8))
            payload = self._take(size)
            opcode = first & 0x0F
            if opcode == OPCODE_PING:
                with self.lock:
                    self.sock.sendall(bytes([0x80 | OPCODE_PONG, 0x80 | len(payload)]) + b"\0\0\0\0" + payload)
            elif opcode == OPCODE_CLOSE:
                message_ = "the browser closed the connection"
                raise CheckError(message_)
            elif opcode in (0, OPCODE_TEXT):
                message += payload
                if first & 0x80:
                    return message.decode()


class Cdp:
    """One page: commands and their answers by id, the console of the page in `logs`."""

    def __init__(self, url: str) -> None:
        self.socket = Socket(url)
        self.next_id = 0
        self.waiting: dict[int, queue.Queue[dict[str, Any]]] = {}
        self.logs: list[str] = []
        threading.Thread(target=self._pump, daemon=True).start()

    def _pump(self) -> None:
        try:
            while True:
                message = json.loads(self.socket.receive())
                if "id" in message:
                    self.waiting.pop(message["id"]).put(message)
                elif message.get("method") == "Runtime.consoleAPICalled":
                    args = message["params"]["args"]
                    self.logs.append(" ".join(str(arg.get("value", arg.get("description"))) for arg in args))
                elif message.get("method") == "Runtime.exceptionThrown":
                    details = message["params"]["exceptionDetails"]
                    self.logs.append("exception: " + json.dumps(details.get("exception", {}).get("description")))
        except (CheckError, OSError):
            for waiting in list(self.waiting.values()):
                waiting.put({"error": "the connection closed"})

    def send(self, method: str, **params: Any) -> dict[str, Any]:
        self.next_id += 1
        answer: queue.Queue[dict[str, Any]] = queue.Queue()
        self.waiting[self.next_id] = answer
        self.socket.send(json.dumps({"id": self.next_id, "method": method, "params": params}))
        message = answer.get(timeout=READY_TIMEOUT)
        if "error" in message:
            raise CheckError(json.dumps(message["error"]))
        return message["result"]

    def evaluate(self, expression: str, await_promise: bool = False) -> Any:  # noqa: FBT001, FBT002
        result = self.send("Runtime.evaluate", expression=expression, returnByValue=True, awaitPromise=await_promise)
        if "exceptionDetails" in result:
            raise CheckError(json.dumps(result["exceptionDetails"]))
        return result["result"].get("value")


class Browser:
    """A headless Chromium process and the pages opened in it."""

    def __init__(self, extra_args: list[str]) -> None:
        self.profile = tempfile.mkdtemp(prefix="zelazo-chrome-")
        program, headless = chrome_command()
        args = [
            program,
            *headless,
            "--no-sandbox",
            "--remote-debugging-port=0",
            f"--user-data-dir={self.profile}",
            "--window-size=1100,800",
            *extra_args,
            "about:blank",
        ]
        self.process = subprocess.Popen(
            args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True
        )
        text = ""
        while True:
            line = self.process.stderr.readline() if self.process.stderr else ""
            if not line:
                message = f"Chromium exited:\n{text}"
                raise CheckError(message)
            text += line
            found = re.search(r"DevTools listening on (ws://\S+)", line)
            if found:
                self.port = urllib.parse.urlsplit(found.group(1)).port
                break
        threading.Thread(target=self._drain, daemon=True).start()

    def _drain(self) -> None:
        while self.process.stderr and self.process.stderr.readline():
            pass

    def new_page(self) -> Cdp:
        connection = http.client.HTTPConnection(LOCALHOST, self.port)
        connection.request("PUT", "/json/new?about:blank")
        created = json.loads(connection.getresponse().read())
        return Cdp(created["webSocketDebuggerUrl"])

    def close(self) -> None:
        self.process.kill()


def until(label: str, check: Callable[[], Any], timeout: float = READY_TIMEOUT) -> Any:
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(POLL)
    message = f"timed out waiting for {label}"
    raise CheckError(message)


def expect(label: str, ok: bool, detail: str = "") -> None:  # noqa: FBT001
    import sys  # noqa: PLC0415

    print(f"{'PASS' if ok else 'FAIL'} {label}{': ' + detail if detail else ''}", file=sys.stderr, flush=True)
    if not ok:
        failures.append(label)


def screenshot(cdp: Cdp, name: str) -> None:
    data = cdp.send("Page.captureScreenshot", format="png")["data"]
    shot_dir.mkdir(parents=True, exist_ok=True)
    (shot_dir / name).write_bytes(base64.b64decode(data))


CANVAS_COLORS = """(() => {
  const canvas = document.querySelector("canvas");
  if (!canvas) return -1;
  const { width, height } = canvas;
  const data = canvas.getContext("2d").getImageData(0, 0, width, height).data;
  const seen = new Set();
  for (let i = 0; i < data.length; i += 4 * 97) seen.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
  return seen.size;
})()"""


def region_hash(x: int, y: int, width: int, height: int) -> str:
    return f"""(() => {{
  const canvas = document.querySelector("canvas");
  const data = canvas.getContext("2d").getImageData({x}, {y}, {width}, {height}).data;
  let hash = 0;
  for (let i = 0; i < data.length; i++) hash = (Math.imul(hash, 31) + data[i]) | 0;
  return hash;
}})()"""


def canvas_size(cdp: Cdp) -> str:
    return cdp.evaluate(
        '(() => { const c = document.querySelector("canvas"); return c ? c.width + "x" + c.height : "none"; })()'
    )


_request_id = 0


def request(cdp: Cdp, method: str, **params: Any) -> dict[str, Any] | None:
    global _request_id  # noqa: PLW0603
    _request_id += 1
    line = json.dumps({"jsonrpc": "2.0", "id": _request_id, "method": method, "params": params})
    answer = cdp.evaluate(f"zelazoRequest({json.dumps(line)})", True)  # noqa: FBT003
    return None if answer is None else json.loads(answer)


def field_value(cdp: Cdp) -> str | None:
    answer = request(cdp, "tree", interactive=True) or {}
    for node in answer.get("result", {}).get("nodes", []):
        if node.get("key") == "name":
            return node.get("state", {}).get("value", {}).get("text")
    return None


def settle(seconds: float = 0.5) -> None:
    time.sleep(seconds)


def click(cdp: Cdp, x: float, y: float) -> None:
    at = {"x": x, "y": y, "button": "left", "clickCount": 1}
    cdp.send("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
    cdp.send("Input.dispatchMouseEvent", type="mousePressed", **at)
    cdp.send("Input.dispatchMouseEvent", type="mouseReleased", **at)


def chord(cdp: Cdp, key: str, code: str, key_code: int, commands: list[str] | None = None) -> None:
    """Control goes first, as on a keyboard: winit's web backend reports a key's modifiers only after the key itself."""
    control = {"key": "Control", "code": "ControlLeft", "windowsVirtualKeyCode": CONTROL_CODE, "modifiers": 2}
    ctrl = {"key": key, "code": code, "windowsVirtualKeyCode": key_code, "modifiers": 2}
    cdp.send("Input.dispatchKeyEvent", type="rawKeyDown", **control)
    cdp.send("Input.dispatchKeyEvent", type="rawKeyDown", commands=commands or [], **ctrl)
    cdp.send("Input.dispatchKeyEvent", type="keyUp", commands=[], **ctrl)
    cdp.send(
        "Input.dispatchKeyEvent", type="keyUp", key="Control", code="ControlLeft", windowsVirtualKeyCode=CONTROL_CODE
    )


def tap(cdp: Cdp, x: float, y: float) -> None:
    cdp.send("Input.dispatchTouchEvent", type="touchStart", touchPoints=[{"x": x, "y": y}])
    cdp.send("Input.dispatchTouchEvent", type="touchEnd", touchPoints=[])


def type_text(cdp: Cdp, text: str) -> None:
    for char in text:
        cdp.send("Input.dispatchKeyEvent", type="keyDown", key=char, text=char)
        cdp.send("Input.dispatchKeyEvent", type="keyUp", key=char)


def open_page(browser: Browser, url: str, metrics: dict[str, Any], pages: list[Cdp], *, canvas: bool = True) -> Cdp:
    """A page of `browser` on `url`, once its module started (and, with `canvas`, drew a first frame on a 2D canvas)."""
    cdp = browser.new_page()
    pages.append(cdp)
    cdp.send("Runtime.enable")
    cdp.send("Page.enable")
    cdp.send("Emulation.setDeviceMetricsOverride", mobile=False, **metrics)
    counter = """
    window.zelazoPresented = 0;
    const put = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (...args) { window.zelazoPresented++; return put.apply(this, args); };"""
    cdp.send(
        "Page.addScriptToEvaluateOnNewDocument", source="Error.stackTraceLimit = 80;" + (counter if canvas else "")
    )
    cdp.send("Page.navigate", url=url)
    until("the module to start", lambda: cdp.evaluate("window.zelazoReady === true || window.zelazoError || false"))
    expect("module started without an error", cdp.evaluate("window.zelazoError ?? null") is None)
    if canvas:
        colors = until("a first frame", lambda: max(cdp.evaluate(CANVAS_COLORS), 0) > 1 and cdp.evaluate(CANVAS_COLORS))
        expect("the canvas has a drawn frame", colors > 1, f"{colors} distinct colors sampled")
    return cdp


def panicked(cdp: Cdp) -> bool:
    return any("panicked" in line or line.startswith("exception") for line in cdp.logs)
