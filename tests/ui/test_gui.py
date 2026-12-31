"""End-to-end Playwright UI, layout, theme, and evidence verification for MovePlanner."""

from __future__ import annotations

import importlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from typing import Any, Generator
from urllib.request import urlopen

from playwright.sync_api import Page, expect, sync_playwright
import pytest

ROOT_DIR = Path(__file__).resolve().parents[2]
EXE_NAME = "MovePlanner.exe" if os.name == "nt" else "MovePlanner"
EXE_PATH = ROOT_DIR / "target" / "release" / EXE_NAME
SHOTS_DIR = ROOT_DIR / "assets" / "screenshots"
EVIDENCE_PATH = ROOT_DIR / "tests" / "ui_evidence.json"
NODE_ID = "tests/ui/test_gui.py::test_full_ui_matrix_and_controls"


def _find_server_cmd() -> tuple[list[str], str, Path]:
    if EXE_PATH.is_file():
        return [str(EXE_PATH), "--headless-server", "0"], "exe", ROOT_DIR
    debug_path = ROOT_DIR / "target" / "debug" / EXE_NAME
    if debug_path.is_file():
        return [str(debug_path), "--headless-server", "0"], "exe", ROOT_DIR
    npx = "npx.cmd" if os.name == "nt" else "npx"
    return [
        npx,
        "vite",
        "preview",
        "--host",
        "127.0.0.1",
        "--port",
        "4173",
        "--strictPort",
    ], "vite", ROOT_DIR / "ui"


def _wait_server_url(proc: subprocess.Popen[str], kind: str) -> str:
    if kind == "vite":
        deadline = time.monotonic() + 20.0
        url = "http://127.0.0.1:4173/"
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"Preview exited early: {proc.returncode}")
            try:
                with urlopen(url, timeout=2.0) as resp:
                    if resp.status == 200:
                        return url
            except Exception:
                time.sleep(0.25)
        raise RuntimeError("Timed out waiting for Vite preview")

    deadline = time.monotonic() + 20.0
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"Host exited prematurely: {proc.returncode}")
        if proc.stdout is not None:
            line = proc.stdout.readline().strip()
            if line.startswith("LISTENING "):
                return line.split(" ", 1)[1].strip()
        time.sleep(0.05)
    raise RuntimeError("Timed out waiting for headless server URL")


@pytest.fixture()
def app_url() -> Generator[str, None, None]:
    cmd, kind, proc_cwd = _find_server_cmd()
    proc = subprocess.Popen(
        cmd,
        cwd=str(proc_cwd),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    try:
        url = _wait_server_url(proc, kind)
        with urlopen(url, timeout=5.0) as resp:
            assert resp.status == 200
        yield url
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5.0)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5.0)


def _toolchain_root() -> Path | None:
    for cand in (
        os.environ.get("ADT_ROOT", ""),
        str(ROOT_DIR / ".toolchain" / "ai-dev-tools"),
        str(Path.home() / "projects" / "ai-dev-tools"),
    ):
        if cand and (Path(cand) / "src" / "adt" / "linter" / "ui_engine.py").exists():
            return Path(cand)
    return None


def _attach_source_hashes(interactions: list[dict[str, Any]]) -> None:
    root = _toolchain_root()
    if root is None:
        return
    src_dir = str(root / "src")
    sys.path.insert(0, src_dir)
    try:
        ui_config = importlib.import_module("adt.linter.ui_config")
        ui_engine = importlib.import_module("adt.linter.ui_engine")
        manifest = ui_engine.build_manifest(ROOT_DIR, ui_config.load_ui_config(ROOT_DIR))
        hashes = {c.id: c.source_hash for c in manifest.controls}
        for entry in interactions:
            digest = hashes.get(entry["control_id"])
            if digest:
                entry["source_hash"] = digest
    finally:
        if src_dir in sys.path:
            sys.path.remove(src_dir)


def _collect_metrics(page: Page) -> dict[str, Any]:
    return page.evaluate(
        """() => {
          const doc = document.documentElement;
          const rawFileInputs = Array.from(document.querySelectorAll('input[type="file"]'))
            .filter(el => !el.closest('.ui-file-dropzone')).length;
          const buttons = Array.from(document.querySelectorAll('button, select'));
          const smallTargets = buttons
            .filter(el => {
              const r = el.getBoundingClientRect();
              return r.width > 0 && r.height > 0 && r.height < 42;
            })
            .map(el => el.getAttribute('data-testid') || el.textContent || 'btn');
          return {
            theme: doc.getAttribute('data-theme'),
            innerWidth: window.innerWidth,
            innerHeight: window.innerHeight,
            scrollWidth: doc.scrollWidth,
            bgColor: getComputedStyle(document.body).backgroundColor,
            rawFileInputs,
            smallTargets,
          };
        }"""
    )


def _luminance(rgb: str) -> float:
    nums = [int(p) for p in "".join(c if c.isdigit() else " " for c in rgb).split()]
    if len(nums) < 3:
        return 0.0
    red_term = 0.2126 * nums[0]
    green_term = 0.7152 * nums[1]
    blue_term = 0.0722 * nums[2]
    return red_term + green_term + blue_term


def test_full_ui_matrix_and_controls(app_url: str) -> None:
    update_mode = os.environ.get("UPDATE_UI_EVIDENCE") == "1"
    update_screenshots = os.environ.get("UPDATE_PLANNER_SCREENSHOTS") == "1"
    SHOTS_DIR.mkdir(parents=True, exist_ok=True)
    console_errors: list[str] = []
    page_errors: list[str] = []
    bad_responses: list[str] = []
    interactions: list[dict[str, Any]] = []

    def rec(control_id: str, kind: str, screen: str, state: str = "enabled") -> None:
        interactions.append(
            {
                "control_id": control_id,
                "input_kind": kind,
                "trusted": True,
                "control_state": state,
                "test_node_id": NODE_ID,
                "sequence_number": len(interactions) + 1,
                "screen_state_id": screen,
            }
        )

    def wait_idle(page: Page, timeout_ms: int = 25000) -> None:
        page.wait_for_function("() => document.body.getAttribute('aria-busy') === null", timeout=timeout_ms)

    def check_reset_lock(page: Page, screen: str, *controls: str) -> None:
        menu = page.get_by_test_id("more.toggle")
        menu.click()
        page.get_by_test_id("more.reset_preset").click()
        dialog = page.get_by_role("dialog", name="Reset scenario changes?")
        assert dialog.is_visible()
        for control_id in controls:
            control = page.get_by_test_id(control_id).first
            assert control.is_disabled(), control_id
            assert control.evaluate("node => Boolean(node.closest('[inert]'))"), control_id
            rec(control_id, "mouse", screen, "disabled")
        page.keyboard.press("Tab")
        assert dialog.locator(":focus").count() == 1
        dialog.get_by_test_id("confirm.cancel").click()
        assert not dialog.is_visible()
        expect(page.get_by_test_id("more.reset_preset")).to_be_focused()
        assert all(page.get_by_test_id(control_id).first.is_enabled() for control_id in controls)
        menu.click()

    with sync_playwright() as pw:
        try:
            browser = pw.chromium.launch(headless=True)
        except Exception:  # noqa: 10
            browser = pw.chromium.launch(channel="msedge", headless=True)

        context = browser.new_context(viewport={"width": 1280, "height": 800}, color_scheme="dark")
        page = context.new_page()
        page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda err: page_errors.append(str(err)))
        page.on("response", lambda r: bad_responses.append(f"{r.status} {r.url}") if r.status >= 400 else None)

        page.goto(app_url, wait_until="networkidle")
        page.wait_for_selector('#kpiWinnerTotal:not(:has-text("--"))', timeout=25000)
        wait_idle(page)
        page.wait_for_timeout(150)

        m_dark = _collect_metrics(page)
        assert m_dark["scrollWidth"] <= m_dark["innerWidth"]
        assert m_dark["rawFileInputs"] == 0
        assert not m_dark["smallTargets"], m_dark["smallTargets"]
        assert _luminance(m_dark["bgColor"]) < 45.0
        if update_screenshots:
            page.screenshot(path=str(SHOTS_DIR / "01_plans_dark.png"), full_page=False)

        page.click('[data-testid="header.theme_toggle"]')
        rec("header.theme_toggle", "mouse", "plans")
        page.wait_for_timeout(150)
        m_light = _collect_metrics(page)
        assert _luminance(m_light["bgColor"]) > 180.0
        if update_screenshots:
            page.screenshot(path=str(SHOTS_DIR / "02_plans_light.png"), full_page=False)

        page.click('[data-testid="header.theme_toggle"]')
        rec("header.theme_toggle", "mouse", "plans")

        page.select_option('[data-testid="header.preset_select"]', "sample_regional_relocation")
        rec("header.preset_select", "mouse", "plans")
        wait_idle(page)
        page.select_option('[data-testid="header.preset_select"]', "sample_cross_country")
        wait_idle(page)

        page.click('[data-tid="plans.select_1"]')
        rec("plans.select_row", "mouse", "plans")
        page.click('[data-testid="plans.toggle_pruned"]')
        rec("plans.toggle_pruned", "mouse", "plans")
        check_reset_lock(page, "plans", "header.preset_select", "header.recalculate", "header.theme_toggle",
                         "more.export_md", "more.reset_preset", "nav.plans", "nav.scenario", "nav.inventory",
                         "nav.sensitivity", "plans.select_row", "plans.toggle_pruned")

        page.click('[data-testid="nav.scenario"]')
        rec("nav.scenario", "mouse", "scenario")
        page.fill('[data-tid="scenario.traveler_name_0"]', "Driver One")
        rec("scenario.traveler_name", "keyboard", "scenario")
        page.click('[data-tid="scenario.traveler_truck_0"]')
        rec("scenario.traveler_truck", "mouse", "scenario")
        page.click('[data-tid="scenario.traveler_truck_0"]')
        page.click('[data-testid="scenario.add_traveler"]')
        rec("scenario.add_traveler", "mouse", "scenario")
        wait_idle(page)
        page.click('[data-tid="scenario.traveler_remove_2"]')
        rec("scenario.traveler_remove", "mouse", "scenario")
        wait_idle(page)
        page.click('[data-tid="scenario.vehicle_fate_0_drive"]')
        rec("scenario.vehicle_fate", "mouse", "scenario")
        page.click('[data-tid="scenario.vehicle_fate_0_drive"]')
        wait_idle(page)
        check_reset_lock(page, "scenario", "scenario.add_traveler", "scenario.traveler_name",
                         "scenario.traveler_truck", "scenario.traveler_remove", "scenario.vehicle_fate")

        page.click('[data-testid="nav.inventory"]')
        rec("nav.inventory", "mouse", "inventory")
        page.fill('[data-tid="inventory.item_name_0"]', "Books Crate")
        rec("inventory.item_name", "keyboard", "inventory")
        page.select_option('[data-tid="inventory.item_decision_0"]', "optimize")
        rec("inventory.item_decision", "mouse", "inventory")
        page.click('[data-testid="inventory.add_item"]')
        rec("inventory.add_item", "mouse", "inventory")
        wait_idle(page)
        page.click('[data-tid="inventory.item_remove_0"]')
        rec("inventory.item_remove", "mouse", "inventory")
        wait_idle(page)
        check_reset_lock(page, "inventory", "inventory.add_item", "inventory.item_name",
                         "inventory.item_decision", "inventory.item_remove")

        page.click('[data-testid="nav.sensitivity"]')
        rec("nav.sensitivity", "mouse", "sensitivity")
        page.wait_for_selector("#tornadoSvgHost img", timeout=15000)
        page.wait_for_selector("#loanMonthlyValue", timeout=15000)
        if update_screenshots:
            page.screenshot(path=str(SHOTS_DIR / "03_sensitivity_loan_dark.png"), full_page=False)

        page.click('[data-testid="more.toggle"]')
        rec("more.toggle", "mouse", "sensitivity")
        page.click('[data-testid="more.export_md"]')
        rec("more.export_md", "mouse", "sensitivity")
        page.click('[data-testid="more.reset_preset"]')
        rec("more.reset_preset", "mouse", "sensitivity")
        page.click('[data-testid="confirm.accept"]')
        rec("confirm.accept", "mouse", "sensitivity")
        wait_idle(page)

        page.click('[data-testid="header.recalculate"]')
        rec("header.recalculate", "mouse", "sensitivity")
        wait_idle(page)

        page.set_viewport_size({"width": 360, "height": 780})
        page.click('[data-testid="nav.plans"]')
        rec("nav.plans", "mouse", "plans")
        page.wait_for_timeout(150)
        m_mob = _collect_metrics(page)
        assert m_mob["scrollWidth"] <= m_mob["innerWidth"]
        if update_screenshots:
            page.screenshot(path=str(SHOTS_DIR / "04_mobile_dark.png"), full_page=False)

        page.set_viewport_size({"width": 1920, "height": 1080})
        page.wait_for_timeout(100)
        m_ultra = _collect_metrics(page)
        assert m_ultra["scrollWidth"] <= m_ultra["innerWidth"]

        browser.close()

    assert not console_errors, console_errors
    assert not page_errors, page_errors
    assert not bad_responses, bad_responses

    if update_mode:
        _attach_source_hashes(interactions)
        payload = json.loads(EVIDENCE_PATH.read_text(encoding="utf-8")) if EVIDENCE_PATH.exists() else {}
        review = [entry for entry in payload.get("interactions", []) if entry["control_id"].startswith("review.")]
        for sequence, entry in enumerate(review, start=len(interactions) + 1):
            entry["sequence_number"] = sequence
        payload.update(run_id=f"playwright-{int(time.time())}", framework="web", commit="head",
                       interactions=interactions + review)
        EVIDENCE_PATH.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
