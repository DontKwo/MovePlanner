---
name: move-intake
description: Start or resume a private case for household moves, freight, parcels, and moving decisions.
---

# Move intake

- Open the existing case if the user is continuing a move. Read `python -m movefinder status CASE` and check for a saved review result before drafting new requests. Keep separate routes, dates, and shipments in separate cases when their quotes are not comparable.
- Ask only for decision-changing details missing from chat or case files: origin and destination city/ZIP and country, pickup and delivery windows, inventory/weight/dimensions, budget, stairs or loading access, packing, storage, insurance/valuation needs, vehicle or pet transport, and how much driving and loading the user can do. For freight, also check pallet/crate size, residential pickup/delivery and liftgate needs. Never assume prohibited or regulated cargo can travel by ordinary parcel or freight.
- Run `python -m movefinder init CASE` once. Populate `data/personal/CASE/research.json` with the route and common scope. Follow `data/sample_case/research.json` for field names. Omit unknown dates and budget; avoid treating tentative dates as fixed. The Rust comparison currently ranks USD quotes. Record non-USD quotes as research rather than silently converting them.
- A well-defined case can start public research with city/ZIP and approximate cargo. Keep exact addresses, phone numbers, bills, quote replies and contact settings private in the case and out of shared screenshots, logs, and the repo history. Do not send contact details for preliminary research.
