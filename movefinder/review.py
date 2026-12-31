"""Tokenized local review with no email or form submission endpoints."""

from __future__ import annotations

from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
from threading import Thread
import time
from typing import Any
from urllib.error import URLError
from urllib.request import urlopen
import webbrowser

from .cases import CaseError, Conflict, DEFAULT_WORKSPACE, ROOT, now, read_json, transition, view, write_json

ASSETS = Path(__file__).with_name("web")
SESSION_ID = re.compile(r"[A-Za-z0-9_-]{1,96}")
CSP = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"


def listening_session(folder: Path) -> str:
    session = os.environ.get("MOVEPLANNER_PI_SESSION_ID") or os.environ.get("PI_SESSION_ID", "")
    if folder.parent != DEFAULT_WORKSPACE.resolve() or not SESSION_ID.fullmatch(session):
        return ""
    try:
        heartbeat = read_json(folder.parent / ".feedback" / f"{session}.json")
        if 0 <= time.time() - heartbeat["seen_ms"] / 1000 <= 10:
            return session
    except (OSError, ValueError, KeyError, TypeError):
        return ""
    return ""


class ReviewServer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, folder: Path) -> None:
        self.folder = folder
        self.token = f"/{secrets.token_urlsafe(32)}/"
        self.session = listening_session(folder)
        self.demo = (folder / "demo.json").is_file()
        super().__init__(("127.0.0.1", 0), ReviewHandler)
        self.host = f"127.0.0.1:{self.server_port}"
        self.url = f"http://{self.host}{self.token}"


class ReviewHandler(BaseHTTPRequestHandler):
    server: ReviewServer

    def log_message(self, format: str, *args: object) -> None:
        return

    def reply(self, code: HTTPStatus, content_type: str, data: bytes) -> None:
        self.send_response(code)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Security-Policy", CSP)
        self.send_header("Referrer-Policy", "no-referrer")
        self.end_headers()
        self.wfile.write(data)

    def json_reply(self, code: HTTPStatus, value: dict[str, Any]) -> None:
        self.reply(code, "application/json; charset=utf-8", json.dumps(value).encode())

    def endpoint(self) -> str | None:
        if self.headers.get("Host") != self.server.host or not self.path.startswith(self.server.token):
            self.json_reply(HTTPStatus.NOT_FOUND, {"error": "Review link not found."})
            return None
        return self.path[len(self.server.token):]

    def do_GET(self) -> None:
        endpoint = self.endpoint()
        if endpoint is None:
            return
        assets = {"": ("review.html", "text/html"), "review.css": ("review.css", "text/css"),
                  "review.js": ("review.js", "text/javascript"), "theme.css": ("theme.css", "text/css")}
        if endpoint in assets:
            filename, content_type = assets[endpoint]
            self.reply(HTTPStatus.OK, content_type + "; charset=utf-8", (ASSETS / filename).read_bytes())
        elif endpoint == "ping":
            self.json_reply(HTTPStatus.OK, {"ready": True})
        elif endpoint == "state":
            comparison = read_json(self.server.folder / "comparison.json")
            self.json_reply(HTTPStatus.OK, {"comparison": comparison, "status": view(self.server.folder),
                                          "demo": self.server.demo, "chat_listening": bool(listening_session(self.server.folder))})
        else:
            self.json_reply(HTTPStatus.NOT_FOUND, {"error": "Unknown review page."})

    def do_POST(self) -> None:
        endpoint = self.endpoint()
        if endpoint is None:
            return
        if (self.headers.get("Origin") != f"http://{self.server.host}"
                or self.headers.get_content_type() != "application/json"):
            self.json_reply(HTTPStatus.FORBIDDEN, {"error": "Open the local review page to make changes."})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 100000:
                raise CaseError("Invalid or oversized review action.")
            self.connection.settimeout(5)
            body = json.loads(self.rfile.read(length))
            if not isinstance(body, dict):
                raise CaseError("Invalid review action.")
            if endpoint == "action":
                self.json_reply(HTTPStatus.OK, transition(self.server.folder, body))
            elif endpoint == "done":
                result = {"closed_at": now(), "session_id": self.server.session, "result_id": secrets.token_hex(16)}
                write_json(self.server.folder / "review-result.json", result)
                self.json_reply(HTTPStatus.OK, {"closed": True})
                Thread(target=self.server.shutdown, daemon=True).start()
            else:
                self.json_reply(HTTPStatus.NOT_FOUND, {"error": "Unknown review action."})
        except Conflict as exc:
            self.json_reply(HTTPStatus.CONFLICT, {"error": str(exc)})
        except (ValueError, TimeoutError) as exc:
            self.json_reply(HTTPStatus.BAD_REQUEST, {"error": str(exc)})


def serve(folder: Path, ready: Path | None = None) -> None:
    with ReviewServer(folder) as server:
        endpoint = folder / "review-session.json"
        write_json(endpoint, {"url": server.url})
        try:
            if ready is not None:
                write_json(ready, {"url": server.url})
            else:
                print(server.url, flush=True)
            server.serve_forever(poll_interval=0.1)
        finally:
            if endpoint.exists() and read_json(endpoint).get("url") == server.url:
                endpoint.unlink(missing_ok=True)


def review_url(folder: Path) -> str:
    try:
        url: str = read_json(folder / "review-session.json")["url"]
        if not re.fullmatch(r"http://127\.0\.0\.1:\d{1,5}/[A-Za-z0-9_-]{43}/", url):
            return ""
        with urlopen(url + "ping", timeout=1) as response:
            return url if response.status == HTTPStatus.OK else ""
    except (URLError, ValueError, TypeError, KeyError, OSError):
        return ""


def launch(folder: Path, *, open_browser: bool) -> str:
    url = review_url(folder)
    if not url:
        with tempfile.TemporaryDirectory(dir=folder) as startup_dir:
            ready = Path(startup_dir) / "ready.json"
            flags = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
            with (folder / "review.log").open("w", encoding="utf-8") as log:
                process = subprocess.Popen(
                    [sys.executable, "-m", "movefinder", "--workspace", str(folder.parent),
                     "review", folder.name, "--serve-to", str(ready)],
                    cwd=ROOT, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                    creationflags=flags, start_new_session=os.name != "nt",
                )
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline and not ready.is_file() and process.poll() is None:
                time.sleep(0.05)
            if not ready.is_file():
                if process.poll() is None:
                    process.terminate()
                raise CaseError("Review could not start. Check the local review.log.")
            url = read_json(ready)["url"]
    if open_browser:
        webbrowser.open(url, new=1)
    return url
