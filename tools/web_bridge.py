"""Usage: python3 -I tools/web_bridge.py [--no-open] [DIRECTORY=tmp/web] [PORT=8000]

Serves the page built by `just web-build` and bridges the control protocol: open http://localhost:PORT/?control in any
browser (also on a phone in the same network, the bridge listens on every interface and asks for no password: use a
network you trust) and write JSON-RPC requests, one per line, on stdin; the answers go to stdout, one line each. Logs go
to stderr. The page is opened in the default browser unless `--no-open` is given."""

import http.server
import queue
import sys
import threading
import urllib.parse
import webbrowser
from pathlib import Path

POLL_TIMEOUT = 25.0
MIME = {".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm"}
NEXT = "/__zelazo/next"
ANSWER = "/__zelazo/answer"
DEFAULT_PORT = 8000
ARGS_DIR = 0
ARGS_PORT = 1
NO_OPEN = "--no-open"


def main() -> int:
    args = [arg for arg in sys.argv[1:] if arg != NO_OPEN]
    root = Path(args[0] if len(args) > ARGS_DIR else "tmp/web").resolve()
    port = int(args[1]) if len(args) > ARGS_PORT else DEFAULT_PORT
    requests: queue.Queue[str] = queue.Queue()
    answers: queue.Queue[str] = queue.Queue()
    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), make_handler(root, requests, answers))  # noqa: S104
    threading.Thread(target=server.serve_forever, daemon=True).start()
    print(
        f"bridge: serving {root} on http://localhost:{port}/?control , requests on stdin", file=sys.stderr, flush=True
    )
    if NO_OPEN not in sys.argv:
        threading.Timer(0.3, webbrowser.open, args=(f"http://localhost:{port}/?control",)).start()
    for line in sys.stdin:
        if line.strip():
            requests.put(line.strip())
            print(answers.get(), flush=True)
    server.shutdown()
    return 0


def make_handler(
    root: Path, requests: "queue.Queue[str]", answers: "queue.Queue[str]"
) -> type[http.server.BaseHTTPRequestHandler]:
    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            path = urllib.parse.urlsplit(self.path).path
            if path == NEXT:
                try:
                    body = requests.get(timeout=POLL_TIMEOUT).encode()
                except queue.Empty:
                    self.send_response(204)
                    self.end_headers()
                    return
                self.send_response(200)
                self.send_header("content-type", "text/plain")
                self.send_header("content-length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
                return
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

        def do_POST(self) -> None:
            if urllib.parse.urlsplit(self.path).path != ANSWER:
                self.send_error(404)
                return
            answers.put(self.rfile.read(int(self.headers.get("content-length", "0"))).decode())
            self.send_response(204)
            self.end_headers()

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002, ARG002
            return

    return Handler


if __name__ == "__main__":
    sys.exit(main())
