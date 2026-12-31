"""Fill exact, approved field labels in a visible browser; leave submission to the user."""

from __future__ import annotations

from importlib import import_module
import os
from pathlib import Path
from typing import TYPE_CHECKING
from urllib.parse import urlsplit

from .cases import CaseError, view

if TYPE_CHECKING:
    from playwright.sync_api import Locator, Page


def origin(url: str) -> tuple[str, str | None, int | None]:
    parts = urlsplit(url)
    return parts.scheme, parts.hostname, parts.port or (443 if parts.scheme == "https" else 80)


def fields_for(page: Page, values: dict[str, str]) -> list[tuple[Locator, str, str]]:
    resolved: list[tuple[Locator, str, str]] = []
    for label, value in values.items():
        field = page.get_by_label(label, exact=True)
        if field.count() != 1 or not field.is_visible() or not field.is_editable():
            raise CaseError(f"Cannot find one editable field labeled {label!r}. Fill it manually in the provider's form.")
        limits = field.evaluate("""el => ({tag: el.tagName, type: el.type, max: el.maxLength,
            options: el.tagName === 'SELECT' ? Array.from(el.options, option => option.label) : []})""")
        if limits["tag"] not in {"INPUT", "TEXTAREA", "SELECT"} or (
            limits["tag"] == "INPUT" and limits["type"] not in {"text", "email", "tel", "date", "number", "url"}
        ):
            raise CaseError(f"Cannot fill this field type: {label!r}.")
        length = len(value.encode("utf-16-le")) // 2
        if limits["max"] is not None and limits["max"] >= 0 and length > limits["max"]:
            raise CaseError(f"{label!r} allows {limits['max']} characters. Revise and reapprove the request.")
        if limits["tag"] == "SELECT" and limits["options"].count(value) != 1:
            raise CaseError(f"The approved option for {label!r} is not uniquely available.")
        resolved.append((field, value, limits["tag"]))
    return resolved


def fill_fields(page: Page, approved_url: str, values: dict[str, str]) -> None:
    if origin(page.url) != origin(approved_url):
        raise CaseError("The provider redirected to a different website. Verify it before providing any details.")
    fields = fields_for(page, values)
    for field, value, tag in fields:
        if origin(page.url) != origin(approved_url):
            raise CaseError("The form moved to another website during filling.")
        if tag == "SELECT":
            field.select_option(label=value, timeout=4000)
        else:
            field.fill(value, timeout=4000)


def fill_approved(folder: Path, draft_id: str) -> None:
    if (folder / "demo.json").exists():
        raise CaseError("The synthetic demo cannot open external provider forms.")
    draft = next((item for item in view(folder)["drafts"] if item["payload"]["id"] == draft_id), None)
    if draft is None or draft["state"] != "awaiting_confirmation" or draft["payload"]["channel"] != "form":
        raise CaseError("Approve the exact form and choose Open approved form in review first.")
    try:
        playwright_api = import_module("playwright.sync_api")
    except ImportError as exc:
        raise CaseError("Browser filling needs Playwright with Chromium. Copy the approved fields from review to fill it manually.") from exc
    payload = draft["payload"]
    values = {key: value for key, value in payload["fields"].items() if value}
    values[payload["message_field"]] = payload["message"]
    with playwright_api.sync_playwright() as playwright:
        try:
            browser = playwright.chromium.launch(headless=False, channel=os.environ.get("MOVEPLANNER_BROWSER"))
            page = browser.new_page()
            page.goto(payload["destination"], wait_until="domcontentloaded", timeout=20000)
            fill_fields(page, payload["destination"], values)
            print("Fields filled. Verify them in the browser; you control submission. Close the browser when finished.", flush=True)
            page.wait_for_event("close", timeout=0)
        except playwright_api.Error as exc:
            raise CaseError("Browser filling could not finish. Review or copy the approved fields manually; no submission was attempted.") from exc
