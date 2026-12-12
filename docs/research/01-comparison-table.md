# GUI toolkit comparison (Rust), as of 2026-11-11

Reliability legend: **[M]** = measured in the real device application (egui/iced/slint-reference skills, 150 screens, i.MX6/8 + desktop), **[W]** = from web search (2025/2026 surveys, READMEs, blogs - secondary sources), **[K]** = from my knowledge, not verified today. For investment decisions, check [K] and [W] at the source.

"Rune" = I assume `anomalyco/rune` (a new GPU-based UI framework in Rust, pre-release). There is also an unrelated scripting language Rune (rune-rs), described in 04-alternatives-and-building-blocks.md.

## 1. Main table

| | egui 0.37 | iced 0.14 | Slint 1.18 | GPUI (Zed) | Xilem/Masonry 0.4 (git main) | Dioxus Native / Blitz | Rune (anomalyco) |
|---|---|---|---|---|---|---|---|
| Model | immediate mode | Elm (state/update/view) | declarative `.slint` DSL + Rust glue | hybrid: entities + element tree built every frame (retained-ish) | reactive view (SwiftUI/Elm) over retained Masonry | React-like `rsx!` + HTML/CSS (Stylo) | `view(&State)->El` functions, keyed retained tree, `Model<T>` outside views |
| Renderer | glow or wgpu (wgpu by default since 0.34 [W]) | wgpu or tiny-skia (CPU) | FemtoVG / Skia / software; FemtoVG-WGPU since 1.16 [W] | Metal / Vulkan(wgpu) / DX11, custom | Vello (GPU compute), vello_cpu | Vello (wgpu), Blitz | wgpu, custom uber-quad SDF, glyph atlas, Slug, vello_gpu |
| Text | epaint + skrifa/harfrust (0.37), grayscale, no LCD [M] | cosmic-text, good [M] | own shaping + hinting, good [M] | custom (CoreText/DirectWrite/cosmic-text per OS) | Parley | Parley | Parley + harfrust + skrifa + fontique |
| Layout | own cursor-based, no "pixel exact" [M] | row/column, no absolute (helper) [M] | own, constraint-based, stretch [M] | flexbox-like (Taffy) | own, new in Q1 2026 [W] | CSS flex/grid/block (Taffy + Stylo) | Taffy (flex/grid/block) |
| A11y (AccessKit) | yes, always since 0.34; improved in 0.37 [W] | **none** / fails [W] | yes, good; 1.18 sees input contents [W] | weak / none [W] | AccessKit, quality uncertain [W] | WebView2 (desktop webview) ok; native: early | AccessKit planned, tree = agent inspection tree |
| IME | works (default font without CJK) [W] | 0.14 added input method [W] | works [W] | **panic in IME**, no text input [W] | works (Narrator gets the position wrong) [W] | webview: ok | "the riskiest area", not done yet |
| Stock widgets | medium (combo, slider, modal, TextEdit) | basic, no tabs/dialog | the most (std-widgets, fluent/material/cupertino/cosmic styles) | almost none; gpui-component 75+ (0.9.0) [W] | few | HTML/CSS (web ecosystem only in webview) | rune-kit (embryonic) |
| Testability / AI | egui_kittest, **egui_mcp (0.35)**, AccessKit tree, snapshots; kittest enforces an accessible name [W] | headless testing + time-travel debug (0.14) [W] | MCP element tree, `slint-viewer`, live preview [M] | headless GPUI tests (Zed) [K] | Masonry tests (headless harness) [K] | RSX hot reload; web tests | **headless: render to PNG, tree dump, scripted input** (main pitch) |
| Typing / errors | plain Rust: strong, but UI is stringly (Id::new("x")), runtime errors (id collisions) [M] | Rust: strong, Message enum; `Id` at runtime | **`.slint` compiler: errors with location before the Rust build**, enums, property types | Rust, strong | Rust, strong (view types can be monstrous) | `rsx!` macro: messages can be weak | Rust, but `El` is type-erased |
| Idle CPU/GPU | repaint on demand; but a full window redraw every frame, 1 draw call/clip rect [M] | reactive rendering since 0.14 [W] | retained, redraws only the dirty region (femtovg/software) [M] | full frame, GPU-heavy but fast [K] | retained, but not yet polished [K] | web model | "draws at up to 120 Hz only while animating, stands still at rest" (plan) |
| Compilation (small/large UI) | edit 0.5-1 s; clean release 56 s; 150 screens edit 0.6-0.8 s [M] | edit 0.8-1.6 s dev, 4-6 s release; clean rel 80 s [M] | **edit 48-250 s on a large UI (44 MB generated)**; interpreter 1-2 s [M] | heavy (Zed deps) [K] | medium [K] | heavy (Stylo) [K] | unknown |
| Release binary | 14.6 MB [M] | 30 MB [M] | 84 MB (large UI) [M] | large [K] | ? | large (Stylo) [K] | ? |
| Maturity | very high (30M downloads [W]) | high (COSMIC DE [K]), 0.x | high, stable 1.x API | production in Zed; Windows/Linux/web: stable in Zed, web experimental [W] | alpha [W] | Blitz beta/pre-alpha [W] | **pre-release, vibe-coded per HN, does not accept PRs** [W] |
| License | MIT/Apache-2.0 | MIT | GPL-3 / Royalty-free 2.0 / commercial | Apache-2.0 (gpui) [K] | Apache-2.0 [K] | MIT/Apache [K] | MIT |
| API stability | 0.x, changes every release | 0.x, changes every release | stable 1.x | unstable, versions tied to Zed tags | unstable | unstable | unstable |

## 2. Second tier of players (shorter)

| | Model / render | Pros | Cons | Source |
|---|---|---|---|---|
| Freya | own model (moved away from Dioxus), Skia | partial Narrator/IME, promising | "not for serious use" (2025) | [W] |
| Floem (Lapce) | signals (leptos-like), wgpu/Vello | reactivity, Lapce | **IME and a11y broken** (2026 survey) | [W] |
| Makepad | own DSL + GPU shaders, live design (hot reload) | very fast, hot reload, Robrix/Moly | poor documentation, its own world | [W]/[K] |
| Vizia | reactive + lenses, femtovg/wgpu | Fluent l10n | small community, maintenance risk | [W] |
| Ribir | declarative, Skia/wgpu | - | small community | [K] |
| Cushy (Kludgine) | reactive, wgpu | concise API | small ecosystem | [W] |
| Tauri 2 | webview + Rust backend | most mature, <10 MB, mobile, plugins | untyped IPC (without specta), webview inconsistency, DOM as the performance ceiling | [W] |
| Relm4 / GTK4 | native GTK | native look | system C libraries, weak GTK4 Narrator | [W] |
| Qt (cxx-qt / qmetaobject) | Qt | the most complete | build (Nix/SemVer), license, FFI | [W] |
| Flutter + flutter_rust_bridge | Skia/Impeller | mature | two worlds, state broke the text field in a 2025 test | [W] |

## 3. Strengths and weaknesses in brief (three main ones + Slint)

### egui
Strengths: the simplest mental model, the fastest compilation, `TextEdit` handles cursor/selection/IME, easy headless tests (kittest, mcp), pure Rust, MIT/Apache. [M]
Weaknesses: grayscale text AA, no pixel-level layout control, focus/scroll/animation state is on your side, full window redraw, API churn, no OSK, the stock `Spinner` forces continuous repaint. [M]

### iced
Strengths: clean Elm architecture, widgets are functions (crate split), good text, 0.14 added reactive rendering, headless tests, hot reload, IME. [M][W]
Weaknesses: `text_input` without focus events, `scrollable` without mouse dragging, no absolute layout, few widgets, styles in closures (verbose), weak a11y, 0.x. [M]

### Slint
Strengths: a DSL like a UI description, the best stock widgets, a11y and IME, **the compiler catches UI errors before Rust**, enums/types on both sides, live preview, embedded/MCU, stable 1.x. [M][W]
Weaknesses: **compile time scales dramatically** (160-340 s clean, edit 48-250 s for a large UI), the UI cannot be split into crates, two worlds (DSL + Rust), GPL/commercial license, Flickable without overshoot. [M]

### GPUI
Strengths: very fast, proven in Zed, a strong entity/context model, gpui-component provides many widgets. [W]
Weaknesses: no text input in the core, crates.io versions diverge from GitHub, IME panic, development subordinate to Zed, Linux/Windows/web less polished, unstable API. [W]

## 4. What this means for the goal "AI builds the GUI, strong types, low CPU/GPU"

- No ready-made toolkit meets all four at once. Closest: **Slint** (types + per-step errors + a11y, but compilation and license), **egui** (fast AI loop + kittest/mcp, but text/layout/full redraw), **Rune** (exactly this "agent-first" headless vision, but not production-ready).
- Details of the architecture of our own solution and the building blocks to reuse: `04-alternatives-and-building-blocks.md` and `05-ai-first-design.md`.
