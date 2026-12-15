"""Talking to data_storer: which server, which snapshots it already has, uploading and comparing.

The server is $DATA_STORER (host:port), else the first of 127.0.0.1:8787 and the docker gateway at port 8787 that
answers - inside a container `localhost` is the container, and the machine that runs data_storer is the gateway.
"""

import contextlib
import io
import json
import os
import struct
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile
from pathlib import Path
from typing import Any

DEFAULT_PORT = 8787


def gateway() -> str | None:
    """The default route's gateway (a docker host seen from inside a container), or None."""
    with contextlib.suppress(OSError, ValueError, IndexError), Path("/proc/net/route").open() as table:
        for line in list(table)[1:]:
            fields = line.split()
            if fields[1] == "00000000":
                return ".".join(str(byte) for byte in struct.pack("<I", int(fields[2], 16)))
    return None


def reachable(server: str) -> bool | None:
    try:
        with urllib.request.urlopen(f"http://{server}/api/version", timeout=2):
            return True
    except (OSError, ValueError):
        return False


def resolve_server(given: Any = None) -> str:
    """host:port of data_storer: `given` (a host:port or a URL), $DATA_STORER, else a probed default."""
    chosen = given or os.environ.get("DATA_STORER")
    if chosen:
        return urllib.parse.urlparse(chosen if "//" in chosen else f"//{chosen}").netloc
    candidates = [f"127.0.0.1:{DEFAULT_PORT}"] + ([f"{gateway()}:{DEFAULT_PORT}"] if gateway() else [])
    for server in candidates:
        if reachable(server):
            print(f"data_storer: {server}")
            return server
    msg = f"error: no data_storer answers at {', '.join(candidates)}; set DATA_STORER=host:port"
    raise SystemExit(msg)


def call(
    server: str,
    method: str,
    path: str,
    payload: Any = None,
    raw: bytes | None = None,
    content_type: str | None = None,
) -> tuple[int, Any]:
    """(status, decoded JSON or None) of one request."""
    data, headers = raw, {}
    if payload is not None:
        data, headers = json.dumps(payload).encode(), {"Content-Type": "application/json"}
    if content_type:
        headers["Content-Type"] = content_type
    request = urllib.request.Request(f"http://{server}{path}", data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=300) as answer:  # noqa: S310 - the URL is always http
            body = answer.read()
            return answer.status, (json.loads(body) if body else None)
    except urllib.error.HTTPError as error:
        body = error.read().decode(errors="replace")
        msg = f"error: data_storer refused {method} {path} ({error.code}): {body}"
        raise SystemExit(msg) from None
    except OSError as error:
        msg = f"error: data_storer at {server} failed: {error}"
        raise SystemExit(msg) from None


def call_answered(
    server: str,
    method: str,
    path: str,
    payload: Any = None,
    raw: bytes | None = None,
    content_type: str | None = None,
) -> Any:
    """The decoded JSON of a request whose answer must have a body."""
    _, answer = call(server, method, path, payload, raw, content_type)
    if answer is None:
        msg = f"error: data_storer answered {method} {path} with an empty body"
        raise SystemExit(msg)
    return answer


def find_snapshot(server: str, project: str, rev: str, implementation: str) -> Any | None:
    """The stored snapshot of this revision and implementation, or None (also when the project does not exist yet)."""
    query = urllib.parse.urlencode({"rev": rev, "implementation": implementation})
    try:
        _, found = call(server, "GET", f"/api/projects/{urllib.parse.quote(project)}/snapshots?{query}")
    except SystemExit as stop:
        if "(404)" in str(stop):
            return None
        raise
    return found[0] if found else None


def zip_directory(run: Any) -> bytes:
    archive = io.BytesIO()
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zipped:
        for folder, _, files in os.walk(run):
            for name in files:
                path = str(Path(folder, name))
                zipped.write(path, os.path.relpath(path, run))
    return archive.getvalue()


def upload(server: str, project: str, run: Any) -> Any:
    """Sends a report directory (a data_storer.json and what it names) as one request; returns the answer."""
    boundary = uuid.uuid4().hex
    body = (
        (
            f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="upload.zip"\r\n'
            f"Content-Type: application/zip\r\n\r\n"
        ).encode()
        + zip_directory(run)
        + f"\r\n--{boundary}--\r\n".encode()
    )
    return call_answered(
        server,
        "POST",
        f"/api/projects/{urllib.parse.quote(project)}/uploads",
        raw=body,
        content_type=f"multipart/form-data; boundary={boundary}",
    )


def compare(server: str, project: str, before_id: Any, after_id: Any) -> Any:
    """Compares two stored snapshots (the server orders them by date); returns the comparison with its `url`."""
    return call_answered(
        server,
        "POST",
        f"/api/projects/{urllib.parse.quote(project)}/comparisons",
        {"before": before_id, "after": after_id},
    )
