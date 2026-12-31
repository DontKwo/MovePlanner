"""Private case files, quote scoring, and transactional outreach review state."""

from __future__ import annotations

from contextlib import contextmanager
from datetime import UTC, datetime
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import tempfile
from typing import Any, Iterator
from urllib.parse import quote, urlencode, urlsplit

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_WORKSPACE = ROOT / "data" / "personal"
SAMPLE = ROOT / "data" / "sample_case"
CASE_ID = re.compile(r"[a-z0-9][a-z0-9_-]{0,63}")
DRAFT_ID = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,95}")
EMAIL = re.compile(r"[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+")
STATES = {
    "approve": ({"draft"}, "approved"),
    "revoke": ({"approved"}, "draft"),
    "skip": ({"draft", "approved"}, "skipped"),
    "restore": ({"skipped"}, "draft"),
    "handoff": ({"approved"}, "awaiting_confirmation"),
    "sent": ({"awaiting_confirmation"}, "sent"),
    "not_sent": ({"awaiting_confirmation"}, "draft"),
}


class CaseError(ValueError):
    """Input or state requires user or agent attention."""


class Conflict(CaseError):
    """Another action changed the draft or its allowed transitions."""


def now() -> str:
    return datetime.now(UTC).isoformat(timespec="seconds")


def read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, value: Any) -> None:
    with tempfile.NamedTemporaryFile(dir=path.parent, suffix=".tmp", delete=False, mode="w", encoding="utf-8") as stream:
        temp_path = Path(stream.name)
        try:
            json.dump(value, stream, ensure_ascii=False, indent=2)
            stream.write("\n")
            stream.close()
            os.replace(temp_path, path)
        finally:
            stream.close()
            temp_path.unlink(missing_ok=True)


def get_case(workspace: Path, case_id: str) -> Path:
    if not CASE_ID.fullmatch(case_id):
        raise CaseError("Use a case name with lowercase letters, numbers, hyphens or underscores.")
    folder = workspace.resolve() / case_id
    if folder.resolve() != folder:
        raise CaseError("A case cannot link outside its own folder.")
    return folder


def init_case(folder: Path, demo: bool) -> None:
    folder.mkdir(parents=True, mode=0o700)
    research = read_json(SAMPLE / "research.json") if demo else {
        "brief": {"name": folder.name, "origin": "", "destination": "", "scope": ""},
        "coverage": [],
        "providers": [],
    }
    write_json(folder / "research.json", research)
    write_json(folder / "outreach.json", read_json(SAMPLE / "outreach.json") if demo else [])
    if demo:
        write_json(folder / "demo.json", {"as_of": "2099-05-12"})


def run_engine(args: list[str]) -> str:
    binary = os.environ.get("MOVEPLANNER_CLI")
    command = [str(Path(binary).resolve())] if binary else ["cargo", "run", "--quiet", "--locked", "-p", "moveplanner-cli", "--"]
    result = subprocess.run(command + args, cwd=ROOT, capture_output=True, encoding="utf-8", timeout=180, check=False)
    if result.returncode:
        raise CaseError(result.stderr.strip() or "The Rust optimizer failed.")
    return result.stdout


def compare_case(folder: Path) -> dict[str, Any]:
    args = ["compare", str(folder / "research.json")]
    if (folder / "demo.json").is_file():
        args += ["--as-of", read_json(folder / "demo.json")["as_of"]]
    report: dict[str, Any] = json.loads(run_engine(args))
    scenario = folder / "scenario.yaml"
    if scenario.is_file():
        with tempfile.TemporaryDirectory(dir=folder) as work_dir:
            model_result = Path(work_dir) / "optimizer.json"
            run_engine(["solve", str(scenario), "--json", str(model_result)])
            modeled = read_json(model_result)
        write_json(folder / "optimizer.json", modeled)
        winner = modeled["winner"]["winner"]
        report["modeled_plan"] = {
            "feasible_count": modeled["solve"]["n_feasible"],
            "winner": {key: winner[key] for key in ("label", "total_usd", "days", "drive_h")} if winner else None,
        }
    write_json(folder / "comparison.json", report)
    return report


def string(value: Any, label: str, limit: int, *, optional: bool = False) -> str:
    if (not isinstance(value, str) or len(value) > limit or "\0" in value
            or (not optional and not value.strip())):
        raise CaseError(f"Enter {label} (maximum {limit:,} characters).")
    return value.strip()


def https_url(value: Any, label: str) -> str:
    raw = string(value, label, 2048)
    parts = urlsplit(raw)
    if (parts.scheme != "https" or not parts.hostname or parts.username is not None or parts.password is not None
            or any(char.isspace() or ord(char) < 32 for char in raw) or "\\" in raw):
        raise CaseError(f"Use an exact HTTPS address for {label}, without embedded credentials.")
    return raw


def editable(payload: dict[str, Any], edits: dict[str, Any]) -> dict[str, Any]:
    updated = {**payload, "message": string(edits.get("message"), "a message", 12000)}
    if payload["channel"] == "email":
        subject = string(edits.get("subject"), "an email subject", 250)
        if any(ord(char) < 32 for char in subject):
            raise CaseError("The email subject must fit on one line.")
        updated["subject"] = subject
    else:
        fields = edits.get("fields", {})
        if not isinstance(fields, dict) or len(fields) > 24:
            raise CaseError("Use at most 24 verified form fields.")
        updated["fields"] = {string(key, "a form field label", 100): string(value, "a field value", 2000, optional=True)
                             for key, value in fields.items()}
        if payload["message_field"] in updated["fields"] or len(updated["fields"]) != len(fields):
            raise CaseError("Use each form field label once.")
    return updated


def validate_draft(raw: Any, providers: dict[str, str]) -> dict[str, Any]:
    expected = {"id", "provider_id", "channel", "destination", "contact_source", "message", "follow_up_to"}
    if not isinstance(raw, dict) or not isinstance(raw.get("channel"), str) or raw["channel"] not in ("email", "form"):
        raise CaseError("Each draft must be an email or form.")
    if raw.keys() - (expected | ({"subject"} if raw["channel"] == "email" else {"fields", "message_field"})):
        raise CaseError("Draft contains an unknown field.")
    draft_id = string(raw.get("id"), "a draft ID", 96)
    provider_id = string(raw.get("provider_id"), "a provider ID", 96)
    parent = string(raw.get("follow_up_to", ""), "a follow-up ID", 96, optional=True)
    if not DRAFT_ID.fullmatch(draft_id) or provider_id not in providers or (parent and not DRAFT_ID.fullmatch(parent)):
        raise CaseError(f"Invalid draft, provider, or prior request ID for {draft_id}.")
    channel = raw["channel"]
    destination = string(raw.get("destination"), "a contact destination", 2048)
    if channel == "form":
        destination = https_url(destination, "the provider form")
    elif not EMAIL.fullmatch(destination):
        raise CaseError("Use one verified email address per request.")
    payload = {"id": draft_id, "provider_id": provider_id, "provider": providers[provider_id], "channel": channel,
               "destination": destination, "contact_source": https_url(raw.get("contact_source"), "contact evidence"),
               "follow_up_to": parent}
    if channel == "form":
        payload["message_field"] = string(raw.get("message_field"), "the form message field label", 100)
    return editable(payload, raw)


@contextmanager
def database(folder: Path) -> Iterator[sqlite3.Connection]:
    db = sqlite3.connect(folder / "review.sqlite3", timeout=5)
    db.row_factory = sqlite3.Row
    try:
        db.execute("CREATE TABLE IF NOT EXISTS drafts (id TEXT PRIMARY KEY, staged TEXT NOT NULL, "
                   "payload TEXT NOT NULL, state TEXT NOT NULL, version INTEGER NOT NULL, note TEXT NOT NULL)")
        db.execute("CREATE TABLE IF NOT EXISTS events (id INTEGER PRIMARY KEY, draft_id TEXT NOT NULL, "
                   "action TEXT NOT NULL, detail TEXT NOT NULL, timestamp TEXT NOT NULL)")
        with db:
            yield db
    finally:
        db.close()


def log(db: sqlite3.Connection, draft_id: str, action: str, detail: str = "") -> None:
    db.execute("INSERT INTO events(draft_id, action, detail, timestamp) VALUES (?, ?, ?, ?)",
               (draft_id, action, detail, now()))


def stage_case(folder: Path, comparison: dict[str, Any]) -> int:
    providers = {item["provider"]["id"]: item["provider"]["name"]
                 for item in comparison["ranked"] + comparison["pending"]}
    raw = read_json(folder / "outreach.json")
    if not isinstance(raw, list):
        raise CaseError("Outreach must be a list of drafts.")
    drafts = [validate_draft(item, providers) for item in raw]
    if len({item["id"] for item in drafts}) != len(drafts):
        raise CaseError("Duplicate draft IDs in outreach.")
    changed = 0
    with database(folder) as db:
        db.execute("BEGIN IMMEDIATE")
        existing = {row["id"]: row for row in db.execute("SELECT * FROM drafts")}
        threads: dict[tuple[str, str], str] = {}
        for row in existing.values():
            payload = json.loads(row["staged"])
            threads[(payload["provider_id"], payload["follow_up_to"])] = row["id"]
        for item in drafts:
            draft_id = item["id"]
            row = existing.get(draft_id)
            staged = json.dumps(item, sort_keys=True, ensure_ascii=False)
            if row is not None and row["staged"] == staged:
                continue
            thread = (item["provider_id"], item["follow_up_to"])
            parent = existing.get(thread[1])
            if thread[1] and (parent is None or parent["state"] != "sent"
                              or json.loads(parent["payload"])["provider_id"] != thread[0]):
                raise Conflict("A follow-up needs a confirmed prior request to the same provider.")
            if threads.get(thread, draft_id) != draft_id:
                raise Conflict("Review the existing request before staging another for this provider.")
            if row is not None:
                prior = json.loads(row["staged"])
                if (prior["provider_id"], prior["follow_up_to"]) != thread:
                    raise Conflict("A draft ID cannot be reassigned to another provider or thread.")
                if row["state"] in {"awaiting_confirmation", "sent"}:
                    raise Conflict("Previously handed-off content is preserved. Record the outcome before drafting again.")
                db.execute("UPDATE drafts SET staged=?, payload=?, state='draft', version=version+1 WHERE id=?",
                           (staged, staged, draft_id))
            else:
                db.execute("INSERT INTO drafts VALUES (?, ?, ?, 'draft', 1, '')", (draft_id, staged, staged))
            threads[thread] = draft_id
            log(db, draft_id, "staged")
            changed += 1
    return changed


def view(folder: Path) -> dict[str, Any]:
    with database(folder) as db:
        drafts = [{"payload": json.loads(row["payload"]), "state": row["state"],
                   "version": row["version"], "note": row["note"]}
                  for row in db.execute("SELECT * FROM drafts ORDER BY rowid DESC")]
        events = [dict(row) for row in db.execute("SELECT * FROM events ORDER BY id DESC")]
    result = folder / "review-result.json"
    return {"drafts": drafts, "events": events, "review_result": read_json(result) if result.is_file() else None}


def transition(folder: Path, request: dict[str, Any]) -> dict[str, Any]:
    action = string(request.get("action"), "a review action", 40)
    draft_id = string(request.get("id"), "a draft ID", 96)
    link = ""
    with database(folder) as db:
        db.execute("BEGIN IMMEDIATE")
        row = db.execute("SELECT * FROM drafts WHERE id=?", (draft_id,)).fetchone()
        if row is None or type(request.get("version")) is not int or row["version"] != request["version"]:
            raise Conflict("This draft changed elsewhere. Reload its current details before continuing.")
        payload = json.loads(row["payload"])
        state, note, detail = row["state"], row["note"], ""
        if action == "note":
            note = string(request.get("note"), "a note", 3000, optional=True)
        elif action == "save" and state in {"draft", "approved"}:
            edits = request.get("edits")
            if not isinstance(edits, dict):
                raise CaseError("Enter the exact edited draft before saving.")
            payload = editable(payload, edits)
            state = "draft"
        elif action in STATES and state in STATES[action][0]:
            state = STATES[action][1]
            if action in {"sent", "not_sent"}:
                detail = string(request.get("evidence"), "the confirmation or reconciliation evidence", 2000)
            if action == "handoff" and not (folder / "demo.json").is_file():
                link = payload["destination"]
                if payload["channel"] == "email":
                    query = urlencode({"subject": payload["subject"], "body": payload["message"]}, quote_via=quote)
                    link = f"mailto:{quote(link, safe='@')}?{query}"
        else:
            raise Conflict("This action is unavailable for the current draft status.")
        db.execute("UPDATE drafts SET payload=?, state=?, note=?, version=version+1 WHERE id=?",
                   (json.dumps(payload, ensure_ascii=False), state, note, draft_id))
        log(db, draft_id, action, detail)
    return {"status": view(folder), "link": link}
