from __future__ import annotations

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from typing import Any

from playwright.sync_api import Route, expect, sync_playwright
import pytest

from movefinder.cases import CaseError
from movefinder.forms import fill_fields
from test_gui import EVIDENCE_PATH, ROOT_DIR, _attach_source_hashes

NODE_ID = "tests/ui/test_review.py::test_review_round_trip"
VIEWPORTS = [(360, 780), (768, 1024), (1280, 800), (1920, 1080)]


def movefinder(workspace: Path, *args: str) -> str:
    output = subprocess.run(
        [sys.executable, "-m", "movefinder", "--workspace", str(workspace), *args],
        cwd=ROOT_DIR, check=True, text=True, capture_output=True, timeout=75,
    )
    return output.stdout.strip()


def capture_evidence(interactions: list[dict[str, Any]]) -> None:
    if os.environ.get("UPDATE_REVIEW_EVIDENCE") != "1":
        return
    _attach_source_hashes(interactions)
    evidence = json.loads(EVIDENCE_PATH.read_text(encoding="utf-8"))
    previous = [item for item in evidence["interactions"] if not item["control_id"].startswith("review.")]
    for number, entry in enumerate(interactions, start=len(previous) + 1):
        entry["sequence_number"] = number
    evidence["interactions"] = previous + interactions
    EVIDENCE_PATH.write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")


def test_review_round_trip(tmp_path: Path) -> None:
    movefinder(tmp_path, "demo", "sample")
    url = movefinder(tmp_path, "review", "sample", "--no-open")
    assert movefinder(tmp_path, "review", "sample", "--no-open") == url
    interactions: list[dict[str, Any]] = []

    def record(action: str, input_kind: str, state: str = "enabled") -> None:
        interactions.append({"control_id": f"review.{action}", "input_kind": input_kind, "trusted": True,
                             "control_state": state, "test_node_id": NODE_ID, "screen_state_id": "research"})

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=os.environ.get("MOVEPLANNER_BROWSER"))
        for color in ("light", "dark"):
            for width, height in VIEWPORTS:
                context = browser.new_context(viewport={"width": width, "height": height}, color_scheme=color)
                page = context.new_page()
                page.goto(url)
                expect(page.get_by_role("heading", name="Synthetic two-room move")).to_be_visible()
                expect(page.get_by_text("$2,800.00")).to_be_visible()
                assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
                assert page.get_by_role("button", name="Done & close").bounding_box()["height"] >= 44
                page.screenshot(path=str(tmp_path / f"{width}-{color}.png"), full_page=True)
                context.close()

        page = browser.new_page(viewport={"width": 360, "height": 780}, color_scheme="dark")
        errors: list[str] = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(url)
        page.get_by_role("link", name="Review requests").click()
        record("outreach_jump", "mouse")
        expect(page).to_have_url(re.compile("#outreach-title$"))
        page.get_by_role("link", name="Compare quotes").click()
        record("compare_jump", "mouse")
        expect(page).to_have_url(re.compile("#research-title$"))
        page.get_by_text("Quote details", exact=True).last.click()
        expect(page.get_by_text("Unconfirmed", exact=True)).to_be_visible()
        page.get_by_text("Search coverage").click()
        expect(page.get_by_text("blocked on", exact=False)).to_be_visible()
        expect(page.get_by_role("button", name="Open approved email")).to_have_count(0)
        page.get_by_role("button", name="Approve request").click()
        expect(page.get_by_role("heading", name="Approved, unsent")).to_be_visible()
        page.get_by_role("button", name="Edit request").click()
        page.get_by_test_id("review.cancel").click()
        record("cancel", "mouse")
        expect(page.get_by_role("dialog")).to_be_hidden()
        page.get_by_role("button", name="Edit request").click()
        page.get_by_role("textbox", name="Message", exact=True).fill("Please confirm the itemized synthetic quote.")
        paused: list[Route] = []
        page.route("**/action", paused.append)
        page.get_by_test_id("review.save").click()
        record("save", "mouse")
        for control in ("save", "cancel", "drafts", "done"):
            expect(page.get_by_test_id(f"review.{control}")).to_be_disabled()
            record(control, "mouse", "disabled")
        assert len(paused) == 1
        paused[0].continue_()
        page.unroute("**/action", paused.append)
        expect(page.get_by_role("heading", name="Needs approval")).to_be_visible()
        expect(page.get_by_text("Please confirm the itemized synthetic quote.")).to_be_visible()
        page.get_by_role("textbox", name="Note for the AI").fill("Ask about the pickup window.")
        page.get_by_role("button", name="Save note").click()
        expect(page.get_by_role("status")).to_contain_text("Note saved")
        page.get_by_role("combobox", name="Request").press("ArrowDown")
        record("drafts", "keyboard")
        expect(page.get_by_role("heading", name="Quote details", exact=True)).to_be_visible()
        page.get_by_role("button", name="Approve request").click()
        expect(page.get_by_role("heading", name="Approved, unsent")).to_be_visible()
        page.get_by_role("button", name="Open approved form").click()
        expect(page.get_by_role("heading", name="Awaiting confirmation")).to_be_visible()
        expect(page.get_by_text("Demo handoff only", exact=False)).to_be_visible()
        page.get_by_role("button", name="Record sent").click()
        expect(page.get_by_role("status")).to_contain_text("confirmation or reconciliation evidence")
        page.get_by_role("textbox", name="Confirmation or proof nothing went out").fill("Synthetic portal receipt TEST-1.")
        page.get_by_role("button", name="Record sent").click()
        expect(page.get_by_role("heading", name="Sent or submitted")).to_be_visible()
        expect(page.get_by_text("Confirmed sent: Synthetic portal receipt TEST-1.")).to_be_visible()
        page.get_by_test_id("review.done").press("Enter")
        record("done", "keyboard")
        expect(page.get_by_role("status")).to_contain_text("Review finished")
        assert not errors

        endpoint = tmp_path / "sample" / "review-session.json"
        deadline = time.monotonic() + 5
        while endpoint.exists() and time.monotonic() < deadline:
            time.sleep(.05)
        restarted = movefinder(tmp_path, "review", "sample", "--no-open")
        assert restarted != url
        page.goto(restarted)
        expect(page.get_by_text("Please confirm the itemized synthetic quote.")).to_be_visible()
        expect(page.get_by_role("textbox", name="Note for the AI")).to_have_value("Ask about the pickup window.")
        page.get_by_role("combobox", name="Request").select_option("sample-freight-initial")
        expect(page.get_by_role("heading", name="Sent or submitted")).to_be_visible()
        assert page.request.post(restarted + "action", data={}).status == 403
        assert page.request.get(re.sub(r"/[^/]+/$", "/wrong/", restarted)).status == 404
        page.get_by_test_id("review.done").click()
        expect(page.get_by_role("status")).to_contain_text("Review finished")
        browser.close()
    status = json.loads(movefinder(tmp_path, "status", "sample"))
    result_id = status["review_result"]["result_id"]
    assert [event["action"] for event in status["events"]].count("handoff") == 1
    movefinder(tmp_path, "ack-review", "sample", result_id)
    saved_ack = json.loads((tmp_path / "sample" / "review-ack.json").read_text(encoding="utf-8"))
    assert saved_ack["result_id"] == result_id
    capture_evidence(interactions)


def test_form_fill_checks_all_fields_before_typing() -> None:
    with sync_playwright() as playwright:
        page = playwright.chromium.launch(channel=os.environ.get("MOVEPLANNER_BROWSER")).new_page()
        url = "https://sample-freight.example/quote"
        page.route(url, lambda route: route.fulfill(body="""
            <label>Origin <input></label>
            <label>Message <textarea maxlength="10"></textarea></label>
            <label>Consent <input type="checkbox"></label>
        """, content_type="text/html"))
        page.goto(url)
        for fields, error in [({"Origin": "Synthetic", "Message": "Too long for this form"}, "allows 10"),
                              ({"Origin": "Synthetic", "Consent": "Yes"}, "field type"),
                              ({"Origin": "Synthetic", "Phone": "123"}, "cannot find")]:
            with pytest.raises(CaseError, match=re.compile(error, re.I)):
                fill_fields(page, url, fields)
            expect(page.get_by_label("Origin")).to_have_value("")
        with pytest.raises(CaseError, match="different website"):
            fill_fields(page, "https://different.example/", {"Origin": "Synthetic"})
        fill_fields(page, url, {"Origin": "Synthetic", "Message": "Quote?"})
        expect(page.get_by_label("Origin")).to_have_value("Synthetic")
        expect(page.get_by_label("Message")).to_have_value("Quote?")
        expect(page.get_by_label("Consent")).not_to_be_checked()
        page.context.browser.close()
