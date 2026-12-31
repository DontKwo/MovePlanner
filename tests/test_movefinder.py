from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import sys
from urllib.parse import parse_qs, urlsplit

import pytest

from movefinder.cases import Conflict, stage_case, transition, view

ROOT = Path(__file__).resolve().parents[1]


def cli(workspace: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-m", "movefinder", "--workspace", str(workspace), *args],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=75,
        check=False,
    )


def test_demo_through_command_entry_point(tmp_path: Path) -> None:
    result = cli(tmp_path, "demo", "example")
    assert result.returncode == 0, result.stderr
    job = tmp_path / "example"
    comparison = json.loads((job / "comparison.json").read_text(encoding="utf-8"))
    assert comparison["ranked"][0]["provider"]["id"] == "sample-container"
    status = cli(tmp_path, "status", "example")
    assert status.returncode == 0, status.stderr
    assert {item["state"] for item in json.loads(status.stdout)["drafts"]} == {"draft"}
    assert cli(tmp_path, "demo", "example").returncode != 0


def test_invalid_and_missing_case_ids_are_rejected(tmp_path: Path) -> None:
    assert cli(tmp_path, "init", "../outside").returncode != 0
    assert cli(tmp_path, "status", "missing").returncode != 0
    assert not list(tmp_path.iterdir())


def test_failed_comparison_does_not_replace_existing_report(tmp_path: Path) -> None:
    result = cli(tmp_path, "demo", "example")
    assert result.returncode == 0, result.stderr
    job = tmp_path / "example"
    report = (job / "comparison.json").read_bytes()
    (job / "research.json").write_text("{bad", encoding="utf-8")
    assert cli(tmp_path, "compare", "example").returncode != 0
    assert (job / "comparison.json").read_bytes() == report


def test_optional_route_model_remains_separate_from_quotes(tmp_path: Path) -> None:
    opened = cli(tmp_path, "demo", "example")
    assert opened.returncode == 0, opened.stderr
    job = tmp_path / "example"
    shutil.copyfile(ROOT / "scenarios" / "sample_regional_relocation.yaml", job / "scenario.yaml")
    compared = cli(tmp_path, "compare", "example")
    assert compared.returncode == 0, compared.stderr
    report = json.loads((job / "comparison.json").read_text(encoding="utf-8"))
    assert report["modeled_plan"]["feasible_count"] > 0
    assert report["modeled_plan"]["winner"]["total_usd"] > 0
    assert report["ranked"][0]["total_cents"] == 280000
    assert (job / "optimizer.json").is_file()


def test_handoff_blocks_duplicate_and_stale_actions(tmp_path: Path) -> None:
    opened = cli(tmp_path, "demo", "example")
    assert opened.returncode == 0, opened.stderr
    job = tmp_path / "example"
    draft = view(job)["drafts"][0]
    draft_id = draft["payload"]["id"]
    original = {"id": draft_id, "version": draft["version"]}
    with pytest.raises(Conflict, match="unavailable"):
        transition(job, {**original, "action": "handoff"})
    transition(job, {**original, "action": "approve"})
    with pytest.raises(Conflict, match="changed elsewhere"):
        transition(job, {**original, "action": "handoff"})
    handoff = transition(job, {"id": draft_id, "version": 2, "action": "handoff"})
    assert handoff["link"] == ""
    with pytest.raises(Conflict, match="unavailable"):
        transition(job, {"id": draft_id, "version": 3, "action": "handoff"})
    source = job / "outreach.json"
    drafts = json.loads(source.read_text(encoding="utf-8"))
    source.write_text(json.dumps([*drafts, {**drafts[-1], "id": "duplicate"}]), encoding="utf-8")
    report = json.loads((job / "comparison.json").read_text(encoding="utf-8"))
    with pytest.raises(Conflict, match="existing request"):
        stage_case(job, report)
    saved = view(job)["drafts"]
    assert len(saved) == 2
    assert saved[0]["state"] == "awaiting_confirmation"


def test_email_handoff_prepares_exact_message_without_sending(tmp_path: Path) -> None:
    opened = cli(tmp_path, "demo", "example")
    assert opened.returncode == 0, opened.stderr
    job = tmp_path / "example"
    (job / "demo.json").unlink()
    draft = view(job)["drafts"][0]["payload"]
    transition(job, {"id": draft["id"], "version": 1, "action": "approve"})
    handoff = transition(job, {"id": draft["id"], "version": 2, "action": "handoff"})
    target = urlsplit(handoff["link"])
    assert target.scheme == "mailto"
    assert target.path == draft["destination"]
    assert parse_qs(target.query) == {"subject": [draft["subject"]], "body": [draft["message"]]}
    assert handoff["status"]["drafts"][0]["state"] == "awaiting_confirmation"
    assert not any(event["action"] == "sent" for event in handoff["status"]["events"])
