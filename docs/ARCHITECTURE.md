# System Architecture

MovePlanner unifies desktop, Web, CLI, and Android targets around one pure-Rust combinatorial engine in `crates/moveplanner-core`.

## Solver Pipeline

1. **Scenario Resolution (`model.rs`)**: Loads synthetic YAML or CSV inputs and resolves `{v, lo, hi}` uncertainty bands across expected, optimistic, and pessimistic modes.
2. **Configuration Enumeration (`solver.rs`)**: Enumerates legal `N`-traveler crew assignments and `M`-vehicle fate tuples (`Drive`, `Tow`, `ShipOpen`, `ShipEnclosed`, `SellAtOrigin`, `BuyAtDest`), rejecting illegal driver/towing setups early with structured rejection logs.
3. **Cargo Packing and Furniture Selection (`cargo.rs`)**: Evaluates free vehicle trunk capacity, rigid container/trailer packing efficiency, airline checked bags, and parcel overflow, deciding per `Optimize` item whether moving or replacing at destination minimizes cost.
4. **Route and Schedule Evaluation (`routing.rs`)**: Calculates speed-capped travel days, staging shuttle loops, regional fuel segment costs, hotel/food costs, destination tax credit adjustments, and one-at-a-time sensitivity swings.

## Related Documentation

- [Project Overview](../README.md)
- [Developer Guide](DEVELOPMENT.md)
- [User Guide](USER_GUIDE.md)
- [MIT License](../LICENSE)
