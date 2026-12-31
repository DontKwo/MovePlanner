# Developer Guide

MovePlanner uses a shared Rust solver core (`crates/moveplanner-core`) compiled natively for CLI and Tauri v2, and compiled to WebAssembly (`crates/moveplanner-wasm`) for browser Workers and Android WebView.

## Project Structure

- `crates/moveplanner-core`: Domain schema, CSV/YAML parsing, combinatorial solver, loan math, and sensitivity analysis.
- `crates/moveplanner-wasm`: Thin `wasm-bindgen` exports invoked asynchronously by the Web Worker.
- `crates/moveplanner-cli`: Headless CLI (`--self-test`, `solve`, `loan`).
- `src-tauri`: Native Tauri v2 desktop wrapper and loopback automation server.
- `ui`: Vite 6 + React 19 + StyleX frontend consuming `@dontkwo/astryx-ui`.
- `android`: Android `WebViewAssetLoader` wrapper bundling `ui/dist`.

## Related Documentation

- [Project Overview](../README.md)
- [System Architecture](ARCHITECTURE.md)
- [AI Agent Rules](../AGENTS.md)
- [Security Policy](../SECURITY.md)
