# Alternatives and building blocks to reuse

## A. Three strategies

| Strategy | Description | Plus | Minus | When |
|---|---|---|---|---|
| 1. Adopt + build an AI layer | egui (or Slint) as the engine; on top a typed builder, schemas, tools for the agent | fastest, mature a11y/IME/text | you inherit the weaknesses (egui: full redraw, text; Slint: compilation, license) | when UX/a11y matter more than full control |
| 2. Assemble your own engine from blocks | winit + wgpu/vello + parley + taffy + accesskit + your own tree model | full control over types, per-step errors, idle=0 | **IME and a11y are months of work**; many platforms (see Rune: "the riskiest") | when that is exactly the product/goal |
| 3. Hybrid: own model/IR, swappable backends | a typed IR (UI tree) compiled to egui/Slint/own renderer | AI works on one typed format; swappable backends; the choice can come later | the cost of two abstractions, the lowest common denominator | recommended as a start (see 05) |

## B. Ecosystem blocks (reuse, do not write)

| Area | Crate | Notes |
|---|---|---|
| Window/input | `winit` | IME incomplete on some platforms (Rune plans its own shells) [W] |
| GPU | `wgpu` | the common denominator; egui 0.36 uses wgpu 30 [W] |
| 2D vectors on GPU | `vello`, `vello_hybrid`, `vello_cpu`, `kurbo`, `peniko` | Linebender; vello_cpu gives a fallback without a GPU |
| CPU raster | `tiny-skia` | fallback without a GPU (iced) |
| SVG | `resvg`/`usvg` | icons; rasterize to a mask and tint [M] |
| Text | `parley`, `fontique`, `harfrust`, `skrifa`, `cosmic-text`, `swash` | the hardest part; do not write your own |
| Layout | `taffy` (flex/grid/block), `stretto`/own for constraints | Taffy is used by many projects |
| CSS (optional) | `stylo` + `stylo_taffy`, `lightningcss` | heavy; for "AI knows CSS" |
| A11y | `accesskit` (+ `accesskit_winit`) | a shared semantics tree; good to use also as the inspection tree for the agent |
| Clipboard/dialogs | `arboard`, `rfd`, `notify-rust`, `tray-icon`, `muda` (menu) | low cost, do not write |
| Text editing | `ropey`, `sum_tree` (Zed), `unicode-segmentation`, `unicode-bidi` | |
| i18n | `fluent`, `icu4x` | `.ftl` + a missing keys test [M] |
| Visual testing | `insta`, `image`, `dssim`/`image-compare`, `egui_kittest` | comparisons without screenshots in git [M] |
| Hot patching | `subsecond` (Dioxus) | ~1 s, statics pitfalls [W] |
| Async | `tokio` + channels -> UI snapshot | the UI/logic seam pattern [M] |

## C. Alternative directions (outside Rust GUI)

| Option | Plus | Minus |
|---|---|---|
| Tauri 2 + TS/React | the most mature, AI knows the web great, a11y/IME for free (webview) | inconsistent webview, the DOM as a performance ceiling, untyped IPC (solution: tauri-specta [K]), more RAM/GPU |
| Dioxus (webview) | Rust end-to-end, RSX hot reload | as above |
| Flutter + flutter_rust_bridge | complete, Impeller | two worlds, state |
| Qt/QML + cxx-qt | full widgets, a11y, maturity | license, build, FFI |
| Compose Multiplatform / Kotlin | mature declarative | outside Rust |
| LVGL | MCU | build, no full a11y |

## D. "Rune" - two meanings

- **anomalyco/rune**: a GPU UI framework (described in 02). Pre-release, MIT, no PRs (the agent opens an issue). Useful for looking at solutions (headless, spring, the a11y tree as the agent tree).
- **rune-rs (the language)**: Rust-like scripts without types, a stack VM, a chapter on hot reload in the book; it was suggested that nightly releases have been frozen since 2023 - check the activity [W]. Alternatives: Rhai (simpler, slower), mlua (Lua), Wasm/Extism for plugins. **For the goal of "strong typing" untyped scripts are out** as a UI layer; possibly as sandboxed plugins.

## E. What no toolkit has (you have to do it yourself)

- OSK (on-screen keyboard), flick lists with Qt physics, content shift above the keyboard [M].
- Pixel-exact layout in egui/iced (Slint has it).
- A uniform per-step error system with codes (none has it; Slint has the best DSL compile errors).
- Damage tracking/partial repaint in egui (there is a hack: [M] performance.md in the egui skill).
