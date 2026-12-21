"""Usage: python3 -I tools/web_serve.py [--no-open] [DIRECTORY=tmp/web] [PORT=8000]

Serves the page built by `just web-build` on http://localhost:PORT/ and opens it in the default browser (`--no-open`
leaves that to you). Stops with Ctrl+C."""

import http.server
import sys
import threading
import urllib.parse
import webbrowser
from pathlib import Path

MIME = {".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm"}
DEFAULT_PORT = 8000
NO_OPEN = "--no-open"


def main() -> int:
    args = [arg for arg in sys.argv[1:] if arg != NO_OPEN]
    root = Path(args[0] if args else "tmp/web").resolve()
    port = int(args[1]) if len(args) > 1 else DEFAULT_PORT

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
            self.send_header("cache-control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:  # noqa: A002, ARG002
            return

    server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
    url = f"http://localhost:{port}/"
    print(f"serving {root} on {url} (Ctrl+C stops)", file=sys.stderr, flush=True)
    if NO_OPEN not in sys.argv:
        threading.Timer(0.3, webbrowser.open, args=(url,)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        return 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
