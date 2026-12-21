"""Usage: python3 -I tools/web_bridge.py [DIRECTORY=tmp/web] [PORT=8000]

Serves the page built by `just web-build` and bridges the control protocol: open http://localhost:PORT/?control in any
browser (also on a phone in the same network, the bridge listens on every interface and asks for no password: use a
network you trust) and write JSON-RPC requests, one per line, on stdin; the answers go to stdout, one line each. Logs go
to stderr."""

import http.server
import queue
import sys
import threading
import urllib.parse
from pathlib import Path

POLL_TIMEOUT = 25.0
MIME = {".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm"}
NEXT = "/__zelazo/next"
ANSWER = "/__zelazo/answer"
DEFAULT_PORT = 8000
ARGS_DIR = 1
ARGS_PORT = 2


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > ARGS_DIR else "tmp/web").resolve()
    port = int(sys.argv[2]) if len(sys.argv) > ARGS_PORT else DEFAULT_PORT
    requests: queue.Queue[str] = queue.Queue()
    answers: queue.Queue[str] = queue.Queue()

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

    server = http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler)  # noqa: S104
    threading.Thread(target=server.serve_forever, daemon=True).start()
    print(
        f"bridge: serving {root} on http://localhost:{port}/?control , requests on stdin", file=sys.stderr, flush=True
    )
    for line in sys.stdin:
        if line.strip():
            requests.put(line.strip())
            print(answers.get(), flush=True)
    server.shutdown()
    return 0


if __name__ == "__main__":
    sys.exit(main())
