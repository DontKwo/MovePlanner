from __future__ import annotations

from collections.abc import Iterator
from contextlib import contextmanager
from itertools import product
import json
import os
from pathlib import Path
import re
from threading import Thread

from playwright.sync_api import Page, expect, sync_playwright

from movefinder.review import ReviewServer
from test_gui import EVIDENCE_PATH
from test_review import movefinder

ACTIONS = ("review.compare_jump", "review.outreach_jump", "review.save", "review.cancel", "review.done")
LINK_TARGETS = {"review.compare_jump": "research-title", "review.outreach_jump": "outreach-title"}


@contextmanager
def review_server(folder: Path) -> Iterator[str]:
    with ReviewServer(folder) as server:
        worker = Thread(target=server.serve_forever, kwargs={"poll_interval": .01})
        worker.start()
        try:
            yield server.url
        finally:
            server.shutdown()
            worker.join()


def try_action(page: Page, action: str, closed: bool) -> bool:
    control = page.get_by_test_id(action)
    status = page.get_by_role("status")
    if closed:
        if action == "review.done":
            expect(control).to_be_disabled()
        else:
            expect(control).to_be_hidden()
        expect(status).to_contain_text("Review finished")
        return True
    if action in LINK_TARGETS:
        control.click()
        expect(page).to_have_url(re.compile(f"#{LINK_TARGETS[action]}$"))
    elif action == "review.done":
        control.click()
        expect(status).to_contain_text("Review finished")
        expect(page.get_by_role("heading", name="Quote comparison")).to_be_hidden()
        return True
    else:
        message = page.locator("#draft .message")
        before = message.inner_text()
        after = "Confirm the synthetic delivery window." if "address" in before else "Confirm the synthetic pickup address."
        page.get_by_role("button", name="Edit request").click()
        editor = page.get_by_role("dialog")
        editor.get_by_role("textbox", name="Message").fill(after)
        control.click()
        expect(editor).to_be_hidden()
        expect(message).to_have_text(after if action == "review.save" else before)
    return False


def verify_sequence(page: Page, folder: Path, sequence: tuple[str, ...]) -> None:
    with review_server(folder) as url:
        page.goto(url, wait_until="domcontentloaded")
        expect(page.get_by_test_id("review.done")).to_be_enabled()
        closed = False
        for action in sequence:
            closed = try_action(page, action, closed)


def test_review_ordered_pairs_and_triples(tmp_path: Path) -> None:
    movefinder(tmp_path, "demo", "matrix")
    folder = tmp_path / "matrix"
    cases: list[dict[str, str | list[str] | bool]] = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(channel=os.environ.get("MOVEPLANNER_BROWSER"))
        page = browser.new_page(viewport={"width": 360, "height": 780}, reduced_motion="reduce")
        for count, case_kind in ((2, "ordered_pair"), (3, "ordered_triple")):
            for sequence in product(ACTIONS, repeat=count):
                verify_sequence(page, folder, sequence)
                cases.append({"context_id": "review", "case_kind": case_kind, "sequence": list(sequence), "passed": True})
        browser.close()
    assert len(cases) == 150
    if os.environ.get("UPDATE_REVIEW_EVIDENCE") == "1":
        evidence = json.loads(EVIDENCE_PATH.read_text(encoding="utf-8"))
        retained = [case for case in evidence.get("cases", []) if case["context_id"] != "review"]
        evidence["cases"] = retained + cases
        EVIDENCE_PATH.write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
