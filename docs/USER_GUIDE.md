# MovePlanner User Guide

MovePlanner helps you compare complete relocation strategies across routes, vehicles, travelers, freight containers, and vehicle buy/sell timing.

## 1. Choose or Import a Scenario

Pick a built-in synthetic preset from the top selector (`Cross-Country Two-Vehicle Relocation` or `Regional Studio Move`), or open **More options -> Import Scenario YAML** to load your own YAML file.

## 2. Ranked Plans and Prune Inspector

The **Ranked Plans** tab lists feasible combinations sorted by total expected cost (cash, replacement car tax deltas, expected risk, and weighted preference costs). Click any row to inspect itemized cost lines and flags. Click **Inspect Pruned Combinations** to see why impossible fleet, towing, or deadline setups were filtered out.

## 3. Travelers, Fleet, and Cargo Inventory

- Under **Scenario and Fleet**, add or remove travelers and configure allowed vehicle fates (`Drive`, `Tow`, `Ship (Open)`, `Ship (Enclosed)`, `Sell at Origin`, `Buy at Destination`).
- Under **Cargo Inventory**, upload a CSV or edit individual items and mark them `Keep`, `Optimize`, or `Leave Behind`. MovePlanner automatically decides whether keeping vs replacing each `Optimize` item lowers net cost.

## 4. Sensitivity and Loan Analysis

Open **Sensitivity and Loan** to inspect the tornado chart across fuel prices, cargo volumes, container quotes, and resale outcomes, and calculate financed monthly payments and total interest.

## Related Documentation

- [Project Overview](../README.md)
- [Desktop Installation Guide](INSTALLATION.md)
- [Android APK Installation Guide](APK_INSTALLATION.md)
- [MIT License](../LICENSE)
