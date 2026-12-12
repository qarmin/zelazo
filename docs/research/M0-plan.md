# Plan M0 - skeleton, headless, CPU reference (awaiting approval, no code yet)

References in parentheses are decision numbers from `../DECISIONS.md`.

## Goal and success criterion
A single `cargo test` command (in the workspace, no GPU, no window) for the `settings` example:
1. builds the tree from the typed API (3), validates it and collects `Diagnostic` (16),
2. computes the Taffy layout with layers (5),
3. builds the display list (2) and renders it with the reference CPU rasterizer to PNG (15),
4. clicks and types by `id`/`idx`, asserts on `Msg` and the tree, replays a recorded `Msg` log (7),
5. compares the PNG with the golden image (0 differing pixels) and writes `tree.json` and `stats.json` with a format version number (26),
6. the warm test finishes in under 1 s, and an edit of a crate above `zelazo-ir` in dev takes under 3 s (19).
Additionally: `cargo build --target aarch64-unknown-linux-gnu` and `x86_64-pc-windows-gnu` (via `cargo zigbuild`) passes for the whole core (9).

## Steps (each ends with a working test)
1. **Repo skeleton.** Turn the current `zelazo` package (hello world) into a workspace with `crates/`; exclude the `spikes/` directory from the workspace (`exclude`), because it has its own `target/`. Configuration from the `rust-setup` skill (rustfmt, clippy, lints, justfile, `debug = 0` profiles), `LICENSE-MIT` and `LICENSE-APACHE` files, `tmp/` in `.gitignore`. Recipes: `just test`, `just cross`, `just build-times`.
2. **`zelazo-ir`:** `Node` with a key (`NodeKey`) and `idx`, a11y role, typed properties, windows (`WindowId`, one used), `Diagnostic` (codes, step, level, node path, hint), a `format: N` header for JSON serialization. No heavy dependencies (only `serde`).
3. **`zelazo-theme`:** tokens (colors, spacing, radii, typography, motion `none` by default), light and dark (neon in M4), loading and validation from RON/JSON with diagnostic codes.
4. **`zelazo-layout`:** a Taffy wrapper (flex, grid, absolute) plus layers (stack/anchor, z-order); the result is rectangles in the tree; layout errors carry the node id.
5. **`zelazo-scene`:** display list (rectangle, rounded rectangle, border, text, image, clip), deterministic order, a skeleton of change tracking (dirty) without GPU.
6. **`zelazo-text` (minimum):** Parley + skrifa for shaping and glyph outlines, fonts **embedded in the repo** (no system fonts in tests, for determinism).
7. **`zelazo-raster-cpu`:** rasterizing the display list through `tiny-skia`; PNG through `png` or `image`.
8. **`zelazo-app`:** `view(&State) -> Node<Msg>`, `update`, `Task<Msg>` on a small thread pool (no `tokio`), UI state store by key, `Msg` log with `replay`.
9. **`zelazo-behavior` and `zelazo-widgets` (minimum):** primitives `Pressable`, `Focusable`, `TextInputCore`; widgets: column, row, card, label, button, checkbox, single-line text field, selection list (simple).
10. **`zelazo-test`:** headless harness: `render_png`, `tree_json`, `click(id)`, `type_text(id, ..)`, `advance(ms)`, assertions, a "warning ends the test" policy, PNG comparison and a diff report.
11. **`examples/settings`:** 3 screens in an explicit registry (`Screen`, `ScreenGroup`, `--screen <id>`), a screen walk writing `screen__state__theme` PNG + JSON to `tmp/`.
12. **Budgets:** a script measuring crate edit time (from `spikes/tools/compile_bench.sh`) as a test with a 3 s threshold.

## Out of scope for M0
Window, wgpu, video, the `text-core` editor, JSON-RPC protocol, MCP, hot reload, data_storer and `tools/visual`, `stable_benchmark`, i18n, animations, multiple windows (only a field in the model), a11y beyond the role fields in the IR.

## Risks and how we will investigate them
- **`tiny-skia` determinism:** the result should not depend on SIMD or on the machine. Test: the same PNG on two machines and with `RUSTFLAGS=-C target-cpu=...`; if it differs by even one pixel, we choose the non-SIMD path or `vello_cpu`.
- **CPU text:** the quality of glyphs from skrifa outlines through tiny-skia (no hinting) may be worse than egui. We accept it in M0 and will assess it in M2 together with the glyph atlas for the GPU.
- **Parley and Taffy compile time** in the first build (spike floor: Parley 10-12 s, Taffy 2 s in dev), so the 1.5-3 s budget applies to edits, not to a clean build.

## What I need from you before the start
1. The choice of embedded fonts (I propose Noto Sans or Inter for the UI and JetBrains Mono for monospace, all OFL).
2. Agreement that `spikes/` stays in the repo outside the workspace (about 19 GB of `target/`, which I can clean after you repeat the GPU runs).
3. Agreement on `tiny-skia` as the first CPU rasterizer, with `vello_cpu` as a fallback option.
