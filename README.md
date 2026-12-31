# MovePlanner <!-- noqa: 102 -->

Find and compare movers, portable containers, freight, parcel shipping, and DIY plans with an AI assistant. Open your assistant in this repository and ask:

> Help me find the best way to move. Research providers, compare costs and delivery windows, and prepare quote requests for my approval.

The assistant gathers your route, dates and shipment details, checks providers and coverage, and ranks comparable written quotes. It can also model DIY or mixed-mode alternatives with the Rust optimizer. When there is something to review, it opens a private browser window. Review sources, edit quote requests, and approve the exact email or form fields. You control final Send or Submit. The assistant can compare confirmed replies in the same case.

## Try a synthetic case

With Python 3.11+ and Rust/Cargo available, run from the repo root:

```sh
python -m movefinder demo sample
python -m movefinder review sample
```

The demo uses fictional providers and disables external outreach. Close review with **Done & close** to save notes and outcomes. In a trusted Pi session with the repo extension loaded, the chat is notified. Otherwise the assistant reads the saved result the next time it checks the case.

## How the repo fits together

| Path | Purpose |
| --- | --- |
| [AGENTS.md](AGENTS.md) and `.agents/skills/` | Intake, provider research, review, and reply workflow |
| `data/personal/` | Gitignored cases: research, drafts, approvals, receipts, and optional route models |
| [`data/sample_case/`](data/sample_case/) | Synthetic case and draft examples |
| `movefinder/` | Local case commands and on-demand browser review |
| `crates/moveplanner-core/` | Rust quote comparison and scenario optimization |
| `ui/`, `src-tauri/`, `android/` | Secondary scenario workbench targets; not required for agent research |

Provider availability, quotes and terms can change. Only comparable written quotes enter the price ranking, and scenario estimates are labeled separately. Keep contact data and provider replies in your private case. [MIT License](LICENSE).
