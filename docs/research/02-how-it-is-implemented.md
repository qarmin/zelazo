# How it is implemented (the pipeline of every toolkit)

Goal: see where the CPU/GPU cost lies, where bugs can appear and what can be reused. Reliability as in 01 ([M] measured, [W] web, [K] from knowledge).

## egui [M]

- Loop: `eframe` (winit) -> `App::ui(&mut Ui)` built **every frame** from scratch -> `epaint` tessellation into triangle meshes -> backend (wgpu by default since 0.34 [W], glow optional).
- Layout: single-pass, a cursor in `Ui` (widgets take space in order), hence no "look-ahead knowledge" (hence the hacks with `Area`/two passes; `request_repaint()` = two passes).
- State: `Memory`/`ctx.data` keeps id -> state (scroll, focus, collapsing), `Id` from string hashes. Id collisions are a **runtime** error.
- Text: since 0.37 `harfrust` (shaping) + `skrifa` + `vello_cpu` (rasterizing glyphs into an atlas), grayscale AA, hinting is there.
- A11y: AccessKit always on since 0.34; custom widgets must call `response.widget_info(..)`, otherwise they are invisible to AccessKit and to tests.
- Cost: full window redraw; 0.2-1.6 ms of egui on a Cortex-A53, but on weak GPUs the GL driver dominates (~90% of the UI thread) - what counts is draw calls (1 per clip rect/texture change), uploads, repaint frequency.
- Tests: `egui_kittest` (headless harness, snapshots), `egui_mcp` (0.35, an inspection protocol reading the AccessKit tree of a running application and sending events) [W].

## iced [M]

- Elm: `State` + `Message` + `update` + `view -> Element`. Widgets implement the `Widget` trait (layout/draw/on_event/operate), the tree is diffed between frames.
- Renderer: `iced_wgpu` (GPU) or `iced_tiny_skia` (CPU; works without a GPU, but slower and with artifacts when scrolling). 0.14: reactive rendering (draw only when needed) [W].
- Text: `cosmic-text` (shaping, fallback, bidi). Variable fonts: bold needs a static Bold file [M].
- Subscriptions: `event::listen_with`, `time::every` - all time and input go through them.
- Operations on widgets (`widget::operation`, `selector`): the only way to do focus/scroll from outside.
- Big limitations [M]: `text_input` without `on_focus`, `scrollable` without mouse drag, no absolute layout.

## Slint [M]

- `.slint` -> Slint compiler (`slint-build`/macro) -> generated Rust (or an interpreter at runtime, a 1-2 s loop). Its own property engine with dependency tracking (reactive bindings, like signals).
- Layout: a constraint solver (min/preferred/max + stretch) at runtime.
- Renderers: FemtoVG (default, pure Rust, OpenGL), Skia, software (CPU, no GPU). Backends: winit, Qt, LinuxKMS, Android.
- Retained: redraw only of dirty regions (software/femtovg) - which is why idle is cheap.
- Compile cost: one huge generated file in one crate (44 MB for 111 `.slint` files), a serial rustc front end; LLVM only in release. Levers: the interpreter, `codegen-units=256` + `incremental` for the UI crate (300 s -> 40-50 s).
- Typing: enums/structs on both sides, callbacks with types. Errors: the Slint compiler gives file:line for UI errors before Rust even starts.

## GPUI [W]/[K]

- Zed: `gpui` (core), `gpui_platform`, backends: `gpui_wgpu` (shared wgpu), `gpui_macos` (Metal), `gpui_linux` (wayland/x11), Windows (Win32 + DirectWrite), `gpui_web` (experimental).
- Model: `Entity<T>` in `App`/`Context` (similar to Rc<RefCell> with a tracked borrow), `Render` returns a tree of `div()`s styled tailwind-like, built every frame, but with a layout/result cache.
- Text: native per OS (CoreText/DirectWrite/cosmic-text) - visual differences between OSes.
- No built-in text field: you copy an example of ~700-800 lines; `gpui-component` adds 75+ components [W].

## Xilem / Masonry / Vello / Parley [W]/[K]

- Linebender's layers: `Xilem` (reactive view, SwiftUI-like) -> `Masonry` (retained widget tree, passes: event, layout, paint, a11y) -> `Vello` (GPU compute 2D renderer; also `vello_cpu`, `vello_hybrid`) + `Parley` (text) + `AccessKit` + `winit`.
- Xilem 0.4.0 (2025-10-29) on crates.io; everything from 2026 (including the new layout) requires git main; surveys describe the state as alpha [W].
- First class: separation of passes and headless testability; the biggest advantage is the **modularity of the building blocks** (Vello, Parley, Taffy, AccessKit, kurbo, peniko used by many projects).

## Dioxus / Blitz [W]

- `rsx!` -> VirtualDom -> (desktop) a webview through wry OR (native) Blitz: Stylo (CSS from Firefox/Servo) + Taffy (flex/grid/block) + Parley + Vello. Dioxus 0.7 introduced Native; 0.8-alpha in progress; Blitz 0.3.0-alpha.6 (2026-06), "beta/pre-alpha, we do not recommend building applications".
- Advantage: CSS as the style language (AI knows it very well). Disadvantage: a huge CSS surface to implement, layout bugs (e.g. writing direction).

## Rune (anomalyco) [W]

- Goal: its own renderer, text, layout, state, animations; 120 Hz; code maintained by agents. Mostly a plan; done: spikes, an experimental web.
- Renderer: wgpu everywhere; one instanced SDF "uber-quad" pass (rounded rectangles, borders, shadows, gradients), a glyph atlas for text, Slug for large/animated glyphs and icons, `vello_gpu` for complex vectors, dual-Kawase blur, a native surface for video, a GPU clip table.
- Layout: Taffy on its own node arena; large lists through a sum tree of row heights (virtualization).
- Text: Parley + HarfRust + skrifa + fontique; a two-level line cache; 4x subpixel horizontally; editing on Zed's `sum_tree`/rope; native IME protocols per platform (plan, "the riskiest").
- State: a keyed retained tree rebuilt from a view function; `Model<T>` outside views; reads subscribe automatically; handlers queued between frames with `&mut` (no re-entrant borrow panic). High-frequency values (scroll, drag) bypass models and bind directly to render properties.
- Animations: every animated property = an analytic spring trajectory; the render thread owns the presented tree, an animation needs no work on the application side (no re-view/layout/diff).
- Pacing: up to 120 Hz only while animating, it stands still at rest; input draws immediately.
- A11y: AccessKit; **the same tree serves the agent as an inspector** - every agent test exercises a11y.
- Hot patching: subsecond (Dioxus) 0.7.10, ~989 ms median (goal 300 ms); pitfalls: closure capture, statics/thread-locals reset, cached `Box<dyn Trait>`, added struct fields.
- Assessment: **the best described vision for your goal** (agent-first, headless, spring animations, little work at idle), but it is mostly one company's plan, a "vibe-coded" project according to critics, and it does not accept PRs. Treat it as a source of ideas and inspiration, not a dependency.

## Shared building blocks (who uses what)

| Block | Role | Used by |
|---|---|---|
| winit | window + input | egui, iced, slint, Xilem, Blitz, Rune |
| wgpu | GPU API | egui, iced, Xilem/Vello, Blitz, Rune, GPUI(web/linux) |
| Vello | 2D vectors on the GPU | Xilem, Blitz, Rune (hybrid) |
| Parley + fontique + harfrust + skrifa | text | Xilem, Blitz, Rune, egui 0.37 (harfrust+skrifa) |
| cosmic-text | text | iced, COSMIC, GPUI (Linux) |
| Taffy | flex/grid/block | Blitz, Rune, Dioxus, Floem, Xilem (new layout?) |
| AccessKit | a11y | egui, Slint, Xilem, Rune, Freya |
| tiny-skia / vello_cpu | CPU raster | iced, egui(glyphy), Slint software |
| resvg/usvg | SVG | everyone, for icons |
