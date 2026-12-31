"""Agent entry point for local moving and shipping research cases."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sqlite3
import subprocess
import sys

from .cases import CaseError, DEFAULT_WORKSPACE, compare_case, get_case, init_case, read_json, stage_case, view, write_json
from .forms import fill_approved
from .review import launch, serve


def parser() -> argparse.ArgumentParser:
    cli = argparse.ArgumentParser(description="Research moving and shipping providers, compare quotes, and open private review.")
    cli.add_argument("--workspace", type=Path, default=DEFAULT_WORKSPACE, help="Private case directory (default: data/personal)")
    commands = cli.add_subparsers(dest="command", required=True)
    descriptions = {
        "init": "Create a private case for the user's move",
        "demo": "Create and score a synthetic case with sample draft requests",
        "compare": "Run Rust quote comparison and save comparison.json",
        "stage": "Compare and stage requests from outreach.json without sending anything",
        "status": "Read saved draft states, notes, and receipts",
        "ack-review": "Mark a specific review result handled after reconciling it",
        "review": "Open the local browser review and return its URL",
        "fill-form": "Fill an approved provider form in a visible browser without submitting",
    }
    for command, help_text in descriptions.items():
        entry = commands.add_parser(command, help=help_text)
        entry.add_argument("case")
        if command == "review":
            entry.add_argument("--no-open", action="store_true", help="Print the URL without opening a browser")
            entry.add_argument("--serve-to", type=Path, help=argparse.SUPPRESS)
        if command == "fill-form":
            entry.add_argument("draft_id")
        if command == "ack-review":
            entry.add_argument("result_id")
    return cli


def run(args: argparse.Namespace) -> None:
    folder = get_case(args.workspace, args.case)
    if args.command in {"init", "demo"}:
        demo = args.command == "demo"
        init_case(folder, demo)
        if demo:
            stage_case(folder, compare_case(folder))
        print(f"Case ready: {folder}")
        return
    if not (folder / "research.json").is_file():
        raise CaseError("Case not found. Create it with init or demo first.")
    if args.command == "status":
        print(json.dumps(view(folder), ensure_ascii=True, indent=2))
    elif args.command == "ack-review":
        path = folder / "review-result.json"
        if not path.is_file() or read_json(path)["result_id"] != args.result_id:
            raise CaseError("That is not the current review result. Check status first.")
        write_json(folder / "review-ack.json", {"result_id": args.result_id})
        print("Review result acknowledged.")
    elif args.command == "compare":
        report = compare_case(folder)
        print(f"{len(report['ranked'])} comparable, {len(report['pending'])} need follow-up. {folder / 'comparison.json'}")
    elif args.command == "stage":
        count = stage_case(folder, compare_case(folder))
        print(f"{count} drafts staged for review. Nothing sent.")
    elif args.command == "review":
        if args.serve_to is not None:
            serve(folder, args.serve_to)
        else:
            compare_case(folder)
            print(launch(folder, open_browser=not args.no_open))
    elif args.command == "fill-form":
        fill_approved(folder, args.draft_id)


def main() -> int:
    args = parser().parse_args()
    try:
        run(args)
    except (ValueError, OSError, sqlite3.Error, subprocess.SubprocessError) as exc:
        print(f"MovePlanner: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
