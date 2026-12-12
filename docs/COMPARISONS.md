# Comparisons with other toolkits

This document is the base for further zelazo tests and optimization. Performance numbers (benchmarks, build times, sizes, GPU, platforms) are in [results/DIFFERENCES_PERFORMANCE.md](results/DIFFERENCES_PERFORMANCE.md) (tables only, generated), discussion and findings in [results/PERFORMANCE_ANALYSIS.md](results/PERFORMANCE_ANALYSIS.md); here is everything that is measured poorly or not at all: amount of code, programming model, widgets, community, funding, licences, work through AI, testability, debugging, hard limits.

Data as of: 2026-11-13; the zelazo parts of sections 1-5 and 7-11 re-checked against the code on 2026-11-25. Versions (measured; newest release as of 2026-11-25 in brackets where newer): egui/eframe 0.37, iced 0.14, Slint 1.18.1 (1.19.1), gpui-ce 0.3 (the gpui spike: gpui-pre 0.3.12 + gpui-component 0.9.1; 0.3.14 + 0.11.0), Rune (git, pinned revision), Svelte 5.55 (5.59.2) + Tauri 2 (2.12.7), Qt 6.11 (6.12.1), zelazo (this repo, wgpu 30, glow 0.18 with glutin 0.32, winit 0.30.13, taffy 0.16, parley 0.13, tiny-skia 0.12 (0.11 only inside winit's `sctk-adwaita`), accesskit 0.25).

## Where the data comes from and how far to trust it

Legend: **[M]** measured by us (a device application, a component library, `spikes/`, `examples/benchmarks`), **[G]** from GitHub (API, issues, PRs, CHANGELOG, CONTRIBUTING), **[S]** from crate sources in `~/.cargo/registry/src` (README, `Cargo.toml`, code), **[W]** from a web search (secondary), **[K]** from knowledge, not verified today. For an investment decision check [W] and [K] at the source.

| source | what it contains | where |
| --- | --- | --- |
| `spikes/*/REPORT.md`, `spikes/results/` | measured: floor (raw wgpu/softbuffer), egui, iced, gpui, Rune; build times `compile.tsv` | this repo |
| GitHub issues and PRs | cases that really hurt users | `tmp/gh/*.txt` (collected 2026-11-13), map in section 7 of the performance file |

A caveat that applies to the whole: the numbers for other toolkits that are not in the benchmark matrix come from older measurements on other machines; current measured numbers (a laptop with Intel UHD, and a device i.MX6 device) are in `docs/results/PERFORMANCE_ANALYSIS.md` sections 3 and 4.

## 1. The candidates in one sentence

| | model | renderer | for what |
| --- | --- | --- | --- |
| **zelazo** | own core built from blocks: IR (a tree of nodes with ids), taffy, parley, display list; widgets as functions returning `Element` | tiny-skia (reference CPU), wgpu (one instanced pass) and glow (OpenGL ES 2.0/3.0, OpenGL 3.3), both GPU renderers verified against the CPU | desktop-first, testable by AI (`tree.json`, screenshots, control by `id`), large lists, editors, many video streams |
| **egui** 0.37 | immediate mode, the whole UI built every frame | wgpu (default since 0.34) or glow (OpenGL) | tools, editors, quick prototypes, a device application (150 screens) |
| **iced** 0.14 | Elm: state, `update`, `view` | wgpu or tiny-skia (CPU) | desktop applications, COSMIC (libcosmic) |
| **Slint** 1.18 | declarative DSL `.slint` + glue in Rust | femtovg (GL), Skia (GL/Vulkan/Metal/D3D/software), software, femtovg-wgpu | embedded and desktop, the most widgets out of the box |
| **gpui-ce** 0.3 | elements + entities, Tailwind-like styling | own: Metal, Vulkan (wgpu), DX11 | community fork of GPUI from Zed; upstream GPUI itself is stalled |
| **Rune** (anomalyco) | a single state `S`, view = function, springs, keyed retained tree | own wgpu (SDF uber-quad) | pre-release written by agents, headless render to PNG and tree dump |
| **Svelte 5 + Tauri 2** | components + reactivity, HTML/CSS in a WebView | system WebView (WebKitGTK, WebView2, WKWebView) | the largest ecosystem, fastest UI development, performance ceiling = DOM |
| **Qt Quick** 6.11 | QML + C++ | scenegraph (GL / software) | reference point (a device application that started in Qt) |

## 2. Amount of code [M]

Non-empty lines, without tests (unless stated otherwise). This is the unmeasurable part of the cost: how much has to be written and read (and an AI model has to read in context).

### 2.1. The same Material 3 library in 6 technologies (~30 components, ~300 views)

| version | component library | gallery | notes |
| --- | --- | --- | --- |
| Svelte | ~5.7k `.svelte`/`.ts` | ~1.3k | HTML/CSS does layout, shadows, transitions, focus, a11y |
| egui | ~10.3k Rust | ~5.8k | everything painted by hand (painter) |
| gpui | ~10.2k Rust | ~3.8k | "Tailwind in Rust" style |
| Slint | ~5.2k `.slint` + 0.2k Rust | ~4.6k `.slint` + 2.2k Rust | the least code, the longest compilation |
| Rune | ~9.2k Rust | ~3.4k | flexbox (taffy), springs instead of CSS transitions |
| iced | ~10.9k Rust | ~3.2k | Elm, styles through closures |

Conclusion: pixel-perfect to a foreign design system costs about 2x more code than Svelte in every Rust framework; Slint is the closest thanks to the DSL.

### 2.2. The same 10 problem demos (egui demo 01-10, lines of application code)

| demo | egui | Slint | iced |
| --- | --- | --- | --- |
| 01 layout (footer, columns, dialog) | 51 | 47 | 106 |
| 02 ellipsis and wrapping | 43 | 54 | 68 |
| 03 click, drag, long press | 64 | 29 | 146 |
| 04 keyboard button vs field focus | 57 | 35 | 83 |
| 05 drawing order (dialog above content) | 46 | 26 | 84 |
| 06 SVG icon in the accent colour | 20 + `egui_extras` | 15 | 30 |
| 07 list of 100k rows, dragging | 52 | 29 | 91 |
| 08 animation and repaint | 38 | 25 | 146 |
| 09 runtime pitfalls | 16 | n/a | 173 |
| 10 text quality | 32 | 20 | 28 |

Slint wins on line count where egui requires manual machinery (03-08). iced is the most verbose in the demos that need interaction state (03, 08, 09). Numbers from different runs differ by a few lines (the README also gives 73/47 for 01 in the iced section); the trend is stable.

### 2.3. A large project: a device application (150 screens)

| version | size |
| --- | --- |
| egui port (`egui_gui`) | ~92k lines of Rust, 28 crates, ~8.5k lines of widgets alone |
| Slint (trial) | 111 `.slint` files, generated Rust 44 MB / 446k lines / 48k functions |
| iced, Slint, egui (`tst_guis`, the same application) | packages in the tree 362 / 437 / 187 |

### 2.4. zelazo [M]

| part | lines |
| --- | --- |
| 19 core crates (`crates/zelazo-*/src`, without unit tests) | 60.9k (68.7k with them); the largest: test 8.9k, widgets 7.5k, gpu 6.9k, shell 5.3k, ir 5.0k, scene 4.5k, raster-cpu 4.3k, app 4.3k, layout 4.0k, text 3.2k, protocol 2.1k |
| crate integration tests (`crates/*/tests`) | 27.5k |
| examples (`examples/*`, with their tests) | benchmarks 1.9k, camera_wall 0.6k, canvas_graph 0.7k, dashboard 0.7k, editor 0.4k, file_table 0.8k, gallery 1.3k, log_viewer 0.6k, settings 1.5k |
| packages in `Cargo.lock` | 459 (347 in the tree of the benchmarks example, all targets) |
| `benchmarks` binary (release, without LTO, build of 2026-11-25) | 28.3 MiB, 19.6 MiB after `strip` |

The own core is a cost that egui, iced or Slint do not have: about 61k lines to maintain instead of a dependency (28.5k on 2026-11-13). In return every stage (diff, layout, text, display list, GPU) is in one repo and readable by AI without descending into foreign sources.

## 3. Programming model and architecture

| | state | layout | widget identity | animations | what hurts |
| --- | --- | --- | --- | --- | --- |
| zelazo | `App::update`/`view`, `Element` with a `key`, scene in IR | taffy: flex, block, grid; f64 scrolling | stable `key`/`id` in the tree, read-only through `tree.json` | `motion` in the style (ease, spring) for colours, `opacity`, `translate` and `scale`, enter transforms, spinning lines, all on the window thread without a view build; rotation of a node not yet | a full `view` pass on change, unless the subtree is in `ViewCx::memo` (see `ui_spot_5000` and `ui_spot_memo_5000`); layout, scene and validation compute only changed nodes; tree depth max 48 |
| egui | in the application, UI rebuilt every frame | own cursor-based, no "pixel exact" | `Id` from a hash; collisions = both widgets click at once | manual (`animate_bool`), `Spinner` repaints endlessly | focus, scroll and animation state on the user's side; full window redraw |
| iced | `update`/`view`, `Message` enum | row/column/stack/grid, no absolute | runtime `Id`, duplicates both get focus | `Animation` + manual `window::frames()` | `text_input` without focus events, no dragging of `scrollable` with the mouse |
| Slint | properties and `animate` in the DSL | own, constraint-based | access from Rust through properties and models | `animate x {}` one line | an element without size = 0x0 in the middle; compilation 20-250 s |
| gpui | entities + `use_keyed_state` | taffy-flex, no z-index | element with an id | no subtree transformation | element positions known only in the next frame |
| Rune | a single `S`, handlers get `&mut S` | taffy | keyed tree | springs as first class | no per-element state complicates libraries |
| Svelte | reactivity, DOM | CSS | DOM | CSS | the whole web ecosystem, but a WebView |

A common pattern that works regardless of framework (from large device and library ports): a `model / services / mock / live / runtime` layer independent of the UI. Changing the framework means replacing the screens, and a "clickable without backend" version (`--backend mock`, `--screen <id>`) comes for free. In zelazo this is `zelazo_app::Scenario` (mock mode) and `Harness`.

## 4. Widgets out of the box

| widget / feature | zelazo | egui | iced | Slint | gpui | Rune |
| --- | --- | --- | --- | --- | --- | --- |
| buttons, checkbox, switch, slider, radio buttons, spin box, link | ✓ | ✓ (no switch, toggle) | ✓ | ✓ | primitives | rune-kit |
| text field (IME, clipboard) | ✓ (undo/redo; IME tested only with synthetic input) | ✓ | ✓ | ✓ | in `gpui_ce_elements` | the whole text is transformed on every key |
| large code editor (100k lines) | ✓ `code_editor` (virtualized) | stock `TextEdit`: 5 MB = 52 ms per character | stock `text_editor`: 1.7 GB RAM and 20 s | `TextEdit`: 50k lines = minutes (#10087, still open; per the maintainer rendering is fixed, editing still lacks a piece table, checked 2026-11-25) | own | `String`, O(document) |
| virtual list | ✓ `virtual_list` (1 million rows) | `show_rows` (fixed height) | no virtualization | `ListView` | `uniform_list` | `virtual_rows` |
| table (resizing, sorting) | ✓ `table` | `egui_extras::Table` | `table` (new) | `StandardTableView` | gpui-component `DataTable` | none |
| tree | ✓ `tree_view` | a third-party project | none | no std | gpui-component | none |
| tabs, dialog, context menu, menu bar, tooltips | ✓ | partly (Window, Modal, Menu) | no tabs or dialog | ✓ | gpui-component | none |
| dock (tabs movable between groups) | ✓ `dock` | `egui_dock`, `egui_tiles` | `pane_grid` | none | gpui-component | none |
| date_picker, color_picker | ✓ | ✓ colour, no date in the core | none | ✓ DatePicker, TimePicker | gpui-component | none |
| charts | ✓ `line_chart`, `bar_chart` | `egui_plot` | `canvas` | none | none | none |
| video (many streams, YUV on GPU) | ✓ `zelazo-video` (RGBA, NV12, I420) | RGBA image | `image::Handle` (drops frames) or own `shader` | `Image` | `img` | Linux: byte upload only |
| split view | ✓ | yes | `pane_grid` | none | gpui-component | none |
| translations | ✓ Fluent, pseudolocalization | no official ones | none | gettext | none | none |
| a11y (AccessKit) | ✓ (`accessibility` feature, off by default) | yes, only labelled widgets | **none** | yes | weak | feature |
| number of widgets in the core | 28 widget functions (plus layout and text helpers) | ~25 + `egui_extras` | ~35 | ~25 + styles | primitives | a stub |

Where zelazo is really weaker than the competition (section 13): macOS unverified, no video decoder by design (frames come from the application's decoder as buffers or GPU surfaces; `examples/camera_wall` brings an MJPEG one), images are PNG, JPEG, TIFF and SVG (image levels, mipmaps, exist since 2026-11-19: `zelazo_scene::image_level`). There is also no ecosystem: egui has `egui_plot`, `egui_dock`, `egui_tiles`, kittest.

## 5. Writing your own widget

| framework | how | difficulty |
| --- | --- | --- |
| zelazo | a function `fn widget(cx: &ViewCx, key, ...) -> Element<Msg>` composes nodes with styles from tokens; events through `Handler`; state through `ViewCx` or the application; tests through `Harness` | easy: the widget is entirely data, visible in `tree.json` |
| egui | measure, `allocate`/`interact`, paint primitives, `widget_info` (a11y) | easy for simple ones, laborious for pixel-perfect |
| iced | a function with `Element<Message>` or the `Widget` trait (layout/draw/on_event) | composing is simple, a custom `Widget` is low-level and hard |
| Slint | a `.slint` component with `Rectangle`/`Text`/`TouchArea`/`FocusScope` | readable; every effect (ripple, shadow, clip) has to be assembled; focus pitfalls |
| gpui | `#[derive(IntoElement)]` + `RenderOnce` | medium; no z-index and no subtree transformation |
| Rune | `struct X<S>` with a builder | medium; no per-element state |
| Svelte | a `.svelte` component + Bits UI | easiest; CSS handles shadows, transitions, focus |

## 6. Community, funding, licences, releases [G]

Data from 2026-11-25 (GitHub API, crates.io, npm); the numbers are a snapshot from that day.

| project | who is behind it | licence | releases | stars | open issues / PRs | bus factor | AI policy in the repo |
| --- | --- | --- | --- | --- | --- | --- | --- |
| egui | Emil Ernerfeldt, sponsored by Rerun (seed 17 million USD 2025) | MIT OR Apache-2.0 | 0.x, a minor every 6-10 weeks, each one breaking; newest 0.37.0 from 2026-10-15 | 32 490 | 972 / 210 | ~2 (emilk 51%, lucasmerlin 17%, both Rerun) | "Agents & LLM policy": a human is responsible, "LLM slop" is closed; 35% of commits from Claude |
| iced | Héctor Ramón, README: sponsored by Kraken/Cryptowatch (Cryptowatch closed 2023) | MIT | 0.x, 0.14 from 2025-12-07 (still the newest), gaps of 7-15 months | 32 131 | 376 / 161 | 1 (hecrj 89%) | no mention |
| libcosmic | System76 | MPL-2.0 | none on crates.io, own fork of iced | 974 | 201 / 22 | better (62 authors) | none |
| Slint | SixtyFPS GmbH (revenue from commercial licences) | GPL-3 OR Royalty-free 2.0 OR commercial; **embedded = commercial** | 1.x since 2023, a minor every 2-3 months, stable API; 1.19.0 from 2026-11-16, 1.19.1 from 2026-11-24 | 24 725 | 567 / 210 | two founders ~50% of commits, wider team (128 authors) | official plugins for Claude/Codex/Cursor + MCP |
| gpui (Zed) | Zed Industries (Series B 32 million USD) | Apache-2.0 (gpui) | crates.io only 0.2.x (0.2.2 from 2025-10-22), upstream has not developed it for external users since 12.2025; weekly snapshots of Zed's gpui as `gpui-pre` (Longbridge, 0.3.14 from 2026-11-23) | 95 728 (all of Zed) | 2 287 / 794 (Zed) | spread out | ban on autonomous agents |
| gpui-ce | community, 2-3 people, 1 owner of the crate | Apache-2.0 | 0.3.0 from 2026-10-20 (still the newest), 0.4 planned with breaking changes | 1 690 | 10 / 24 | low; merges from upstream done by an LLM | "Made by Humans" |
| gpui-component | Longbridge (company) | Apache-2.0 | weekly, now a minor with breaking changes every week (0.9.0 2026-11-02, 0.10.0 2026-11-16, 0.11.0 2026-11-23) | 21 362 | 90 / 10 | 50% of commits from Claude | "fully embraces AI" |
| Rune (anomalyco) | Anomaly (SST, OpenCode), repo from 2026-10-22 | MIT | no releases or tags, pinned rev | 8 064 | 77 / 18 | 80% one author | "We don't take pull requests" |
| Svelte 5 / SvelteKit | Vercel employs the core team | MIT | Svelte 5.x every 1-3 weeks (5.59.2 from 2026-11-25); SvelteKit 3.0 (2026-10), 3.4.0 from 2026-11-18 | 89 906 / 20 924 | 775 / 296 (Svelte), 729 / 204 (Kit) | large | AGENTS.md in the repo |
| Tauri | Tauri Foundation, CrabNebula | Apache-2.0 OR MIT | 2.x stable (2.12.7 from 2026-11-18), 3.0 alpha (3.0.0-alpha.6 from 2026-11-06) | 113 152 | 1 306 / 175 | large | "AI Tool Policy" |
| **zelazo** | one author (Rafał Mikrut) | MIT OR Apache-2.0 | 0.1.0, not published | - | - | **1** | AI writes most of the code; CLAUDE.md, docs and tests as a safety net |

What this means for zelazo: community and ecosystem are the only dimension where zelazo loses to everyone. The gain is full control over the IR, tokens and diagnostics, and no API drift every 2 months (egui) or gaps between releases (iced). The cost is a bus factor of 1 and no ready-made third-party widgets.

Required for maintenance (from the experience of large egui projects): every update of wgpu/winit/taffy/parley with a screenshot comparison (`just screens`, data_storer), and a pitfalls document kept current (`docs/WORKFLOW.md`).

## 7. Working with AI, testability, debuggability

### 7.1. How AI copes with the framework [M] [W]

| framework | model knowledge | typical AI mistakes | iteration (edit to a working build, dev) | rating |
| --- | --- | --- | --- | --- |
| zelazo | only from the repo (CLAUDE.md, docs/) | no training data; saved by the named `key`, types instead of strings, `Diagnostic` instead of a panic | <0.85 s per crate on 2026-11-13 (`just build-times`, not re-measured since; an edit of `zelazo-test` relinked about 90 test programs, 50 s, until its tests became one program, about 4 s, over the 3 s budget) | works thanks to the documents, but every new person/model learns from zero |
| egui | large | API from older 0.x, deadlock through `ctx` inside the `ctx.input` closure | ~1 s | **the best** of the external ones: immediate mode = local reasoning |
| iced | medium, versions mixed | API from before 0.13, nonexistent focus events | ~1 s | good |
| Slint | small-medium | nonexistent DSL properties, silent layout pitfalls | **20-30 s** (release: minutes) | the weakest loop; saved by `slint-viewer --check` |
| gpui(-ce) | small, confused with Zed gpui | API from another branch, nonexistent methods | ~1-1.5 s | works only with its own skill |
| Rune | **none** | everything invented without reading sources | ~1-1.5 s | works, because the README has ~2800 lines |
| Svelte | large, partly Svelte 4 | `export let`, `$:`, `on:click` | HMR <1 s | good with AGENTS.md |

### 7.2. Testing the interface without a human

| | headless screenshot | tree dump | control by id | screenshot comparison | other |
| --- | --- | --- | --- | --- | --- |
| zelazo | ✓ CPU, no window server, **identical on x86_64 and aarch64** | ✓ `tree.json` with `key`, `idx`, rect | ✓ by `key` or `idx` (JSON-RPC/MCP: `settings --stdio\|--mcp\|--control`) | ✓ `tools/visual`, `just screens`, data_storer (`peers` mode and the compensated view) | determinism, `Diagnostic`, a warning in a test = error, `window` in the protocol counts frames; a UI explorer (`Harness::explore`, the `explore` method and MCP tool, `--explore SEED`) acts on what a user can reach, finds keyboard traps and shrinks a failure to a replayable test |
| egui | `egui_kittest` + wgpu | AccessKit | by label/role (kittest) | snapshots | `egui_mcp` (since 0.35), requires an accessible name |
| iced | `iced_test`, `UserInterface` | none | selectors | own | time-travel debug (0.14) |
| Slint | `i-slint-backend-testing`, `slint-viewer` | MCP element tree | by `accessible-*` | own | live preview 1-2 s |
| Rune | **`--snap`, `--tree`, `--script`** without a window, deterministic | JSON from AccessKit | input script | 0 differing pixels between two renders | AT-SPI |
| Svelte | Playwright | DOM | selectors | Chrome | the most mature |

### 7.3. Debuggability (what is visible inside) [M]

| | frame time | what was repainted | what covers what | GPU vs CPU |
| --- | --- | --- | --- | --- |
| zelazo | `window` in the protocol: `presented_frames`, `lost_frames`, `last_paint_us`, `stages`, `last_gpu_us` (timestamp queries, wgpu and glow), `frames: true` for pacing; `--debug-overlay`; startup log of every window (system, variables, wgpu backends one by one with the error) | damage regions (CPU and GPU), idle = 0 frames | `tree.json` with rect and layers | verification of the display list against CPU; `screenshot {source: window}` reads back the GPU frame with its distance from the reference |
| egui | `egui_mcp`, overlay | no (full frame) | built-in inspection | none |
| iced | `--debug-overlay`, time-travel | no (wgpu), tiny-skia tracks it | none | none |
| Rune | `--tree`, deterministic screenshots | none | none | none |
| Slint | no own overlay | yes (software) | live preview | none |

No toolkit in the set gives dirty rects or GPU time without patching; zelazo has dirty rects, a frame counter and GPU time per frame (timestamp queries on wgpu and glow, measured with the debug overlay or `ZELAZO_GPU_TIME=1`).

## 8. Hard limits and pitfalls found in practice

### 8.1. From the egui problem demos (tests, not opinions) [M]

| # | topic | egui | Slint | iced | zelazo |
| --- | --- | --- | --- | --- | --- |
| 02 | ellipsis in multiline text | **better**: `max_rows` + `…` | `elide` with `word-wrap` does not truncate | **no ellipsis**, text cut mid-letter | **as egui**: `TextOverflow::EllipsisAfter(n)` wraps and ends the n-th line in `…` (`a_text_clamped_to_two_lines_is_two_lines_tall_and_draws_nothing_below_them`, `zelazo-test/tests/all/text_overflow.rs`) |
| 03 | click after movement >6 px / after holding >0.8 s | **hurts**: the click is lost | click after 10 px and 1 s | `button` like Slint; long press only on `mouse_area` | a release on the pressed node clicks however far or long it went (no slop, no time limit; `press_and_release_in_stages_clicks_only_when_released_on_the_same_node`); a node with `on_hold` turns a long press into a hold instead (`hold.rs`), a `drag_scrolls` list a move into a pan, a 4 px move still clicks (`a_drag_scrolls_the_list_and_clicks_nothing_while_a_tap_still_clicks`) |
| 04 | virtual keyboard button vs field focus | **hurts**: takes focus | keeps it | **like egui** | a press focuses the button by default as browsers and Qt do; `keeps_focus()` on a key leaves the focus in the field (`a_key_that_keeps_the_focus_leaves_it_in_the_field_and_a_forwarding_row_hands_it_on`, `focus_on_press.rs`; on-screen keyboard tests in `on_screen_keyboard.rs`) |
| 05 | dialog above content | **hurts**: a click on an `Area` raises it above others | order = declaration | like Slint (but `mouse_area` clicks through without `opaque`) | order = layer, then declaration; a click never raises anything (`paint_order_is_layer_first_then_document_order`, `zelazo-layout/tests/layout/main.rs`; `a_modal_hides_everything_of_a_lower_layer_under_it_but_nothing_beside_it`, `hit.rs`; `the_pointer_does_not_reach_through_the_backdrop_of_a_dialog`, `covered.rs`) |
| 06 | SVG icon in the accent colour | **hurts**: `tint` multiplies | `colorize` replaces | `svg::Style { color }` | colour tokens in the style |
| 07 | list of 100k, dragging | tie (both do not scroll with the mouse by default) | tie | **the worst**, no virtualization (1.7 s to build) | `virtual_list` 1 million rows |
| 08 | animation and repaint | works, but `Spinner` repaints endlessly | `animate` | `Animation` + `window::frames()` | `motion`, the window wakes up only during it |
| 09 | runtime pitfalls | `RwLock` deadlock in `ctx.input`, duplicate IDs | n/a | an element above a field loses characters | a panic in the UI = error, `Diagnostic` |
| 10 | text quality | thicker (grayscale AA) | thinner, tighter | thin, tight | drawn like egui: grayscale AA, glyphs hinted by skrifa, coverage lifted by `2c - c^2` in dark themes (`TextRaster` theme setting), CPU and GPU within one level; no screenshot like demo 10 yet (text is only in the general goldens) |

### 8.2. Architectural limits

| limit | where | note |
| --- | --- | --- |
| tree depth max **48** levels | zelazo (`MAX_DEPTH` in `zelazo-ir`, diagnostic `TreeTooDeep`, layout does not touch deeper levels) | measured: the `nested` scenario at 45 levels 750 fps, above the limit the window shows no change |
| text: full parley for every new string | zelazo: plain texts (Latin, digits, common punctuation, one embedded family) are shaped by harfrust directly, without parley | still through parley: other scripts, `TextAdvances::Pixel` themes; `card_full_500` stays slow (ROADMAP Performance 1) |
| the view is built in full on every change | zelazo without `ViewCx::memo` | building the view is about half of the frame with thousands of widgets (`ui_spot_5000`: 26.7 of 49 M instructions); layout, scene and validation have been incremental since 2026-11-15, and `memo` removes the view build as well |
| Material ripple, subtree transformation, group `opacity`, letter-spacing | gpui, iced, Rune partly not | zelazo: group `opacity`, letter-spacing, `translate`, `scale` and `rotate` (a turned node with its subtree) with motion yes |
| GL ES backend | zelazo: glow renderer on OpenGL ES 3.0, OpenGL 3.3 and OpenGL ES 2.0 (run on the i.MX6 Vivante GC2000+ at ES 2.0 and 3.0), plus `cpu-gl` (the CPU frame shown through GL) | egui glow and Slint femtovg work on GL ES 2 as well; zelazo glow has no WGL or CGL context, so it is Linux (EGL) only |
| required GPU | egui (wgpu/GL ES 2 in glow), Slint (GL ES 2 femtovg, Skia, software), iced (wgpu or tiny-skia), gpui/Rune (wgpu), zelazo (wgpu, or glow down to GL ES 2, and the CPU renderer always works) | details in results/DIFFERENCES_PERFORMANCE.md |
| Slint licence | Royalty-free excludes embedded | requires a commercial one for devices |

## 9. Assessment against the zelazo goals (summary)

| goal | zelazo | closest competitor |
| --- | --- | --- |
| fast compilation and iteration | **yes**: crate edit <0.85 s on 2026-11-13, `zelazo-test` about 4 s now | egui/iced ~1 s; Slint 20-250 s |
| interface testable by AI | **yes**: `tree.json`, screenshots, `id`/`idx` | Rune (headless), egui (kittest, mcp) |
| large lists and editors | yes: a million rows and a 5 MB editor at 60 fps on a laptop GPU (about 35% CPU, egui 8-19%) | gpui `uniform_list`, egui `show_rows`; editor custom everywhere |
| video of many streams | yes: YUV on the GPU; 4x1080p60 at 45-48 fps on a laptop GPU (egui 60), 4x4K30 at 19-21 (egui 21-24) | egui (30/30), raw wgpu (floor) |
| pure Rust, simple cross-build | yes (aarch64 in QEMU, identical screenshots) | egui |
| debuggability | yes: startup log, protocol, frames, GPU time, diagnostics, UI explorer | iced (debug overlay, time-travel), egui (inspection) |
| widgets and ecosystem | **weak**: 29 widgets, no ecosystem | Slint (std-widgets), Svelte |
| community, bus factor | **the weakest** | everyone |
| a11y | yes (AccessKit, a cargo feature off by default) | Slint, egui |
| multiple windows, undocking panels | yes: `App::windows`, a dock tab let go outside the dock opens its panel in a window of its own (`DockInput::Undock`) | egui (viewports), Slint |

## 10. What is missing and what to add to the tests

A list of open places from which we make further scenarios (names in `examples/benchmarks`, plan in section 11 of the performance file):

- demos 02-04 in `zelazo-test`: the click, hold and focus-on-press tests exist (section 8.1); an ellipsis after several lines is `TextOverflow::EllipsisAfter(n)`.
- window resize (egui #903 still open; #7858 and #8043 fixed in egui 0.35 by low-latency wgpu presentation, checked 2026-11-25): the window control protocol can ask for a size (`window` `resize`), a scenario that measures frames during a resize is still missing.
- multiple windows (egui #4963, #7885): the `two_windows` scenario exists (`examples/benchmarks`); on native Wayland a covered window gets no frame callbacks, so it measures nothing there (ROADMAP).
- startup time (iced #2455 loading all system fonts, #1300): the startup log already measures the stages and `results/PERFORMANCE_ANALYSIS.md` section 4 has the first frame on the i.MX6 (zelazo 280-350 ms, egui 225-245 ms); a table of time to the first frame for debug and release on the laptop is still missing.
- editor: typing characters into 1/5 MB (spike: egui 52 ms per key): headless, `zelazo-bench --only editor_typing` (a key typed at the end, then the frame painted by the CPU renderer as a window shows it, 900x640) takes a median of 3.4 ms a key in 400 KB and 3.6 ms in 5 MB (2026-11-27, this machine), so a key costs no more in a larger document; in a window the `editor_typing` scenario of `examples/benchmarks` types into the 5 MB editor one key a frame (`results/PERFORMANCE_ANALYSIS.md`), but the other toolkits' scripts have no such scenario to compare with.
- fractional scaling (1.25, 1.5, 2) on Wayland (Tauri/WebKitGTK does not support it, XWayland does not either): `WINIT_X11_SCALE_FACTOR` covers only X11. Headless scales such as 1.5 are tested (`a_display_scale_keeps_the_layout_and_paints_it_with_more_pixels`, `at_a_fractional_scale_an_icon_is_drawn_at_the_size_the_display_shows_it`), a real Wayland window at a fractional scale is not.

## 11. Dependencies: building and running

Legend as above, plus **[ldd]**: measured on binaries built in this container (`ldd` shows linked libraries, `strings` those loaded at runtime through `dlopen`). Machine: Linux x86_64, stable rustc, linker `clang` + `mold` (`~/.cargo/config.toml`).

### 11.1. Building

| frontend | tools | system libraries when linking | notes |
| --- | --- | --- | --- |
| zelazo | rustc, cargo, `clang` + `mold` (linker from the cargo config; the default `cc` also works, slower) | **none** [ldd, rechecked 2026-11-25]: the binary links only `libc`, `libm`, `libgcc_s` | cross: `just cross` (aarch64 through `cargo-zigbuild` for glibc 2.28, a Windows check of every target); the optional `turbojpeg` feature of the `camera_wall` example builds libjpeg-turbo and needs `cmake` (and `nasm` on x86) |
| egui / eframe 0.37 | as above | none [ldd] | wgpu and winit load libraries dynamically |
| iced 0.14 | as above | none [ldd] | as above |
| Rune (git, pinned revision) | as above; `dx` (dioxus-cli) for hot patching | `libxkbcommon.so.0` linked [ldd] | |
| gpui-ce 0.3 | as above | **`libxkbcommon-x11-dev`** (linker: `library not found: xkbcommon-x11`, checked 2026-11-13), the rest from `x11`, `wayland`, `font-kit` (fontconfig, freetype) | the only one that did not build in the container without adding a package (added to the Dockerfile) |
| Slint 1.18 | as above; the `.slint` compiler in `build.rs`; Skia: downloaded prebuilt `skia-bindings` libraries (large, several hundred MB in `target/`) or building Skia with `clang` + `python3` + `ninja` | `fontconfig`, `freetype` (femtovg, Skia); for the `qt` backend Qt | clean build 300 s and up to 6.4 GB RAM for one rustc (compilation section in the performance file) |
| Svelte + Tauri 2 | Node + npm (Vite), Rust, `tauri-cli` | on Linux `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `libayatana-appindicator` (for development headers) [W] | WebKitGTK is also pulled into the runtime image |
| Qt Quick 6.11 | Qt 6 SDK, CMake | all of Qt | reference point from a device application |

### 11.2. Running (Linux)

All native frontends load libraries **at runtime** through `dlopen`, so a missing one does not stop the build, only the window at startup, often with an unclear error. From `strings` of the `benchmarks` binary (zelazo) and `spike-rune` [ldd]:

| library | what for | missing means |
| --- | --- | --- |
| `libvulkan.so.1` + a Vulkan driver (ICD: Mesa RADV/ANV, NVIDIA, lavapipe) | wgpu on Vulkan | the Vulkan backend does not start, then wgpu GL, the software adapter, glow and finally the zelazo CPU renderer |
| `libEGL.so.1` (+ `libGL`) and a GL/GLES driver | wgpu on GL, zelazo glow and `cpu-gl`, egui glow, Slint femtovg | the GL backend does not start |
| `libwayland-client.so.0`, `libwayland-egl.so.1` | window on Wayland | window only through X11 (XWayland) |
| `libX11.so.6`, `libX11-xcb.so.1`, `libxcb.so.1`, `libXcursor.so.1`, `libXi.so.6` | window on X11 | no window on X11 |
| `libxkbcommon.so.0`, `libxkbcommon-x11.so.0` | keyboard (layouts, composition) | winit does not start; **gpui links them, so missing = no binary** |
| `libfontconfig.so.1` | system fonts (zelazo: fallback only in the window, tests on bundled ones) | only bundled fonts |

Additionally [K]: `libdbus`/AT-SPI for accessibility (AccessKit, the `accessibility` feature), `xdg-desktop-portal` for dialog windows (not used by zelazo), clipboard through Wayland/X11 without additional libraries. Window tests require Xvfb, `xdotool` and ImageMagick (`import`, `convert`) (`just test-window`); aarch64 tests `qemu-user`; profiling `samply`, `perf`, `heaptrack`, `hotspot` (profiles in `examples/*/justfile`).

### 11.3. Without a GPU and on weak hardware

- **Without a GPU** (container, CI): zelazo has a CPU renderer (`ZELAZO_RENDERER=cpu`, chosen by itself when no adapter works) and the lavapipe software adapter last in the wgpu plan; the benchmark matrix covers `cpu`, `lavapipe`, `gl-software` (performance file).
- **Required by wgpu**: Vulkan 1.1+ or GL ES 3.0+/GL 3.3+ (API table in the performance file); a GL ES 2 driver (Vivante GC2000, i.MX6) is **not enough** for wgpu, while zelazo's glow renderer, egui glow and Slint femtovg work.
- **Windows and macOS**: no additional libraries (DX12 and Metal are part of the system); zelazo on Windows is compile-only (cross-check), on macOS unverified.
- **Tauri** requires the system WebView (WebKitGTK on Linux, WebView2 on Windows, WKWebView on macOS); fractional scaling on Wayland does not work in WebKitGTK.

## 12. Themes and styling

Read in sources (2026-11-25): `crates/zelazo-theme`, `crates/zelazo-ir/src/tokens.rs`, `crates/zelazo-widgets`; egui 0.37 (`style.rs`, `memory/theme.rs`), iced 0.14 (`iced_core::theme`, `palette.rs`, `iced_widget` `Catalog`, `themer.rs`, `iced_runtime::system`), Slint 1.18.1 (`i-slint-compiler/widgets/*/style-base.slint`, `styling.slint`, `fileaccess.rs`, `i-slint-backend-winit/xdg_desktop_settings.rs`), gpui-component 0.9.1 (the version in the registry: `src/theme/*`, `button/button.rs`, `sizing.rs`), Rune (`crates/rune-kit/src/kit.rs`, `neutral.rs`, `themes/opencode`, `crates/rune/src/runtime/cx.rs`). All cells are [S] unless marked otherwise.

| dimension | zelazo | egui | iced | Slint | gpui-component | Rune |
| --- | --- | --- | --- | --- | --- | --- |
| built-in themes | 3: dark, light, neon (`Builtin`) | 2: `Visuals::dark/light` | 22 (Light, Dark, Dracula, Nord, Solarized, Gruvbox, Catppuccin x4, Tokyo Night x3, Kanagawa x3, ...) | 5 styles (fluent, material, cupertino, cosmic, qt/native), each light and dark | default light and dark (`default-theme.json`); more JSON themes in the git repo [K] | `Kit::neutral(dark)` and the brand theme `themes/opencode` |
| follow the OS dark/light setting | yes: `Task::follow_system_theme(light, dark)` and `--theme system`, from winit `ThemeChanged` (Windows, macOS) and the XDG portal's `color-scheme` with the `system-preferences` feature (Linux) | yes, `ThemePreference::System` reads `raw.system_theme` every frame | yes, `system::theme_changes()` subscription, `Base::default(Mode)` | yes, `ColorScheme` from the XDG portal and winit `ThemeChanged`, plus the system accent color (`accentify` in OKLCH) and font size | on request: `Theme::sync_system_appearance` called by the app | yes, `cx.system_dark()` re-runs the view |
| live switch without restart | yes, `Task::set_theme`, protocol `set` with a built-in or TOML theme | yes, `ctx.set_theme`, `set_style_of` | yes, `theme()` of the app | color scheme at runtime (`Palette.color-scheme`); the style itself at build time (`SLINT_STYLE`, `with_style`) | yes, `Theme::change` | yes, the kit is a value |
| color roles | 21 required: background, surface, surface_variant, on_surface(_muted), accent, secondary, danger, warning, success, info (each with its `on_` text color), border, focus_ring, shadow, selection; app tokens free | no primary/success: selection, hyperlink, `warn_fg`, `error_fg`, panel/window/faint/extreme/code fills | `Palette` of 6 (background, text, primary, success, warning, danger) -> `Extended` adds secondary, each with weak/base/strong and text pairs | `Palette` global: background, foreground, alternate, control, accent, selection (each with foreground), border; styles have ~50 private colors | ~135 `ThemeColor` fields: primary, secondary, danger, warning, success, info (each base/hover/active/foreground), per-component (button, list, table, tab, sidebar, scrollbar, title/status bar, chart) | ~70: bg/text/icon/border at several strengths, surface levels, success/warning/danger/info as `StateColors` |
| surface levels | background, surface, surface_variant | panel, window, faint, extreme, code | background weak/base/strong (`Extended`) | background, alternate, control | background, popover, sidebar, muted, list/table rows | surface base/weak/raised/float/disabled |
| typography | 5 required `type.*` (body, caption, title, heading, mono: family, size, weight, line height, spacing, italic), app adds more | `text_styles` map (Small, Body, Button, Heading, Monospace, named) | none in the theme (app default size) | style font settings (`FluentFontSettings`, `rem` units) | font family/size, mono, `typography_tokens` | 12 `Type` styles |
| spacing, control sizes, density | `space.*` (xs..xl); control sizes as optional `space.control_height`, `control_padding_y`, `mark`, `switch_*`, `table_row`, `table_header`, `tree_row`, `tree_indent` (`ControlSizes`, `ViewCx::controls`; 32, 6, 18, 36x20/14, 26, 30, 24, 16 in the bundled themes), so a touch theme has 48 px targets; a table and a tree take their own `row_height` | `Spacing` (item spacing, button padding, `interact_size`, slider and combo widths) | per-widget `Style` | per-style constants | `spacing_tokens`, per-component `Size` xs/sm/md/lg | radius and numbers in the theme JSON |
| radii, borders | `radius.*` (sm, md, lg, full) or literal px; border width per node (`Style::border_width`), default constant | corner radius per state, window and menu radius, strokes | per-widget `Style` | per style | `radius`, `radius_lg`, `radius_tokens` | `Radius` |
| shadows / elevation | `elevation.*` (none, low, high), one layer | window and popup shadow | per-widget `Style` shadow | `drop-shadow-*` per element | `shadow_tokens` | multi-layer `Elevation` (raised, floating, overlay, per control) |
| focus ring | theme `focus_ring_width`/`offset`, `color.focus_ring`, per node `FocusRing` | no separate ring [K] | per-widget (`Status::Focused` of a text input) | per style | `ring` color | `border_focus` |
| motion | `motion.*` (none, ease, spring), `default_motion = none`; the system's reduced motion (portal `reduced-motion` or GNOME `enable-animations`, `ZELAZO_REDUCED_MOTION`) makes every motion jump | one `animation_time` | none in the theme | per style | `MotionTokens` (durations, easings, springs) and `reduce_motion` | rune-motion with system reduced motion |
| widget variants and overrides | `ButtonKind` Primary/Secondary/Ghost/Danger; `FieldLook` for text fields; otherwise replace the node's `Style` | per widget (`Button::fill`), `ui.style_mut()` | `Catalog` + `.style(\|theme, status\|)` closures; button primary/secondary/success/warning/danger/text/background/subtle | widget properties (`primary`, `colorize-icon`) | `ButtonVariant` Default/Primary/Secondary/Danger/Info/Success/Warning/Ghost/Link/Text/Custom | variants in kit widgets |
| state styles | `-hover`/`-pressed`, `-selected` and `-disabled` color variants swapped by the scene (selected and disabled flow down to the descendants, `surface-selected-hover` chains); focus = ring; the checkbox and switch still pick their disabled colors in code | noninteractive/inactive/hovered/active/open + `disabled_alpha` | `Status` Active/Hovered/Pressed/Disabled (+Focused) per widget | per style | hover/active per role | `hover`, `pressed`, `*_disabled` |
| high contrast, contrast checks | WCAG check of 10 pairs at load (`CONTRAST_PAIRS`, warning `LowContrast`); built-in `high_contrast` theme (white on black, yellow accent, every pair above 7:1) | none | `readable()` picks legible text when generating | none [K] | none | OKLCH scales |
| theme from file, hot reload | TOML (`format`, `extends` a built-in theme or another file, `[light]` and `[dark]` in one file, `@color.x` aliases, validated, diagnostics with hints); protocol `set` with TOML or a path; `--theme brand.toml` and a window that loads it again when it or a file it extends changes (polled twice a second) | `Style` with the `serde` feature, no loader | `Palette` with `serde`, no loader | `.slint` globals; live preview reloads `.slint` | JSON `ThemeSet` (several light/dark themes per file), `ThemeRegistry::watch_dir` reloads on change (notify) | JSON embedded at build time |
| derived palettes | `color.x/NN` opacity; in a theme file `lighter(c, n)`, `darker(c, n)`, `mix(a, b, n)`, `hover(c)`, `pressed(c)`, `weaker(c)`, `stronger(c)` in OKLCH, and `shades = ["accent"]` derives a seed's `-hover`, `-pressed`, `_weak` and `_strong`; the bundled themes keep hand-made values | none | `Extended::generate` in OKLCH (darken, lighten, mix, `readable`) | `accentify` (OKLCH), `with-alpha`, `brighter/darker` | `apply_semantic_config` derives tokens | OKLCH, 12-step scales per hue |
| scale and text size | display scale per window (`Harness::set_scale`, `--unscaled`) times an app zoom (Ctrl +, Ctrl -, Ctrl 0 in a window, 0.5 to 3 in browser steps, `window {zoom}`); no text-only scale | `set_zoom_factor`, Ctrl +/- (`zoom_with_keyboard`) | `scale_factor()` of the app | system font size via the portal, `rem` | `font_size` in the theme | `Cx::zoom` |
| per-subtree theme | yes, colors only: `cx.themed(&theme, |cx| ...)` paints a subtree (or a window's whole view) in another theme's colors, shadows, scheme and focus ring, the window's sizes, type and motion kept | yes, per `Ui` | yes, `Themer` widget | no (globals) | no (global) | kit passed as a value |
| RTL | base direction per subtree (`ViewCx::directed`): text bidi by it, `Start` at the right, `row` reversed; no RTL caret in fields | no [K] | no [K] | text bidi only [K] | no [K] | partial [K] |
| icon theming | SVG as a mask tinted by `foreground` (`SvgSource::new`, `.colors()` keeps file colors) | `Image::tint` | svg `Style` color [K] | `colorize` on `Image` | icon color via text color [K] | `Glyphs` icon set in the kit |
| custom widgets with the theme | yes: same tokens; app tokens as constants (with a test that both themes define them) | read `ui.visuals()` | implement `Catalog` for the theme | read `Palette` | read `cx.theme()` | read the kit |
| tests and screenshots per theme [M] | theme is an axis of screen keys (`screen__state__theme`), `tools/visual/screens.json`, gallery swept in every theme, `monkey` and the explorer switch themes, `dark_tokens.json` snapshot | manual (kittest per theme) | manual | manual | manual | manual |


What zelazo's theming is missing, by usefulness for a desktop app and a device touch application:

1. A per-widget size (gpui-component's `Size` xs/sm/md/lg): the stock control heights, paddings, mark and switch sizes, table and tree rows are `space.*` tokens (a touch theme sets 48 px targets), and only a table and a tree take their own row height.
2. The OS dark/light setting on Linux needs the `system-preferences` feature of `zelazo-shell` (zbus, off by default like `accessibility`); winit does not report it there, and without the feature `--theme system` stays on the dark theme. Following it is there: `Task::follow_system_theme(light, dark)`, `--theme system`, winit `ThemeChanged` on Windows and macOS, the portal's `color-scheme` on Linux.
3. Container colors (a weaker fill of each role for a banner or a chip, as Material's `*_container`); `secondary`, `info`, the `on_` text color of every role and `ButtonKind::Danger` are there.
4. A `-focused` color variant (focus is only the ring), and the disabled marks of the checkbox and switch, still picked in widget code; `-disabled` and `-selected` variants are there.
5. The OS accent color as a seed (Slint, egui); colors derived from a seed in OKLCH are there (`shades`, `lighter`, `mix`, ...).
6. A subtree theme with its own sizes and type: `ViewCx::themed` takes only colors and the look of the theme, because layout, text measuring and carets read the window's theme.
7. Smaller: a border width token, more than one shadow layer per elevation.

## 13. Feature matrix by area

What zelazo has, next to the toolkits of section 1 that have the same thing, grouped so that one row is a family of features. It replaces the old list of finished features: the zelazo column is what the code does today (each cell is covered by tests or an example), the other columns are how far the others go. A cell is `yes`, `partial (what is missing or works only sometimes)`, `no` or `?` (not checked yet). Widgets are in section 4, programming model in section 3, testing in section 7. Cells of other toolkits that are not backed by a section of this document are from knowledge [K] and have to be checked at the source before they drive a decision. Versions as in the header; gpui and Rune are left out here because they were compared feature by feature only in section 4.

### Rendering and performance

| feature | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| renderers: CPU reference, wgpu, OpenGL ES 2.0/3.0 and GL 3.3 (glow); GPU output verified against the CPU | yes (CPU also chosen by itself when no adapter works) | partial (wgpu and glow; CPU only through a third-party backend) | partial (wgpu, tiny-skia) | yes (femtovg, Skia, software) |
| incremental frame: only changed nodes are laid out, turned into commands and drawn | yes (checked against a from-scratch frame) | no (the whole UI is rebuilt every frame) | partial (view rebuilt on each message, widget tree diffed) | yes (retained, dirty tracking) |
| damage regions, partial present | yes (CPU and GPU) | no (full frame) | partial (tiny-skia only) | partial (software renderer) |
| idle means zero frames; frame cap; render thread | yes | yes (repaint on request) | yes (reactive rendering) | yes |
| same pixels on x86_64 and aarch64 (CPU renderer) | yes | no (GPU dependent) | ? | ? |
| video: many streams, YUV on the GPU, frames from an application's decoder without copies | yes (RGBA, NV12, I420, DMA-BUF planes, fit modes, orientation) | partial (RGBA image) | partial (`image::Handle` drops frames, or own shader) | partial (`Image`) |
| large data: virtual list of 1 million rows, tree, table, code editor | yes | partial (`show_rows`, `egui_extras`; stock `TextEdit` slow) | partial (no virtualization, stock editor heavy) | partial (`ListView`; `TextEdit` slow) |
| frame diagnostics: time per stage, GPU time, refused input, debug overlay | yes (`window` in the protocol, F12 overlay) | partial (overlay) | partial (`--debug-overlay`) | no |
| weak hardware: tested on i.MX6 Vivante GC2000+ (OpenGL ES 2.0, program binary cache) | yes | yes (device application of the port) | ? | yes |

### Layout and drawing

| feature | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| flex, block, grid; scrolling in f64; aspect ratio; layers; kept in window, fixed, anchored boxes | yes (taffy) | partial (cursor layout, grid in `egui_extras`) | partial (row, column, stack, grid; no absolute) | yes (own constraint layout) |
| pixel-exact layout | yes | no | no | yes |
| transforms (translate, scale, rotate), opacity, enter transforms, clip along round corners | yes | partial (layer transforms) | no | yes |
| gradients (linear, radial, conic), shadows, background blur, dashed and open borders, per-corner radii | yes | partial (shadows, gradients through meshes) | partial (linear gradient, shadow) | partial (linear, radial, shadow; no blur) |
| transitions of colors, opacity and transforms without a view rebuild (ease, spring), reduced motion | yes | partial (manual `animate_bool`) | partial (manual `Animation`) | yes (`animate`) |
| lines, polygons, arcs, charts (line, bar, area) | yes | yes (`egui_plot` for charts) | partial (`canvas`) | no (no charts) |
| SVG and raster images (PNG, JPEG, TIFF), tinting, mipmaps, pixelated sampling | yes | yes | yes | yes |

### Text

| feature | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| shaping, wrapping, bidi, right-to-left areas | yes (parley, harfrust) | partial (no bidi) | yes (cosmic-text) | yes |
| ellipsis, line limit, clipping, ink drawn past the box | yes | partial (truncate) | partial (no ellipsis) | yes (`elide`) |
| variable fonts, italic, system font fallback (CJK, symbols), own fonts | yes | partial | partial (bold needs a static Bold file) | ? |
| text field and text area: selection, undo and redo, password, invalid state, read only | yes (IME only tested with synthetic input) | yes | yes | yes |
| hinted glyphs and advances on whole pixels per theme, to match another toolkit | yes | partial (hinting) | no | no |

### Input and interaction

| feature | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| focus: ring only from the keyboard, trapped in a modal, forwarding, focus on show, reveal focused node | yes | partial (ring always, no modal trap) | partial | yes (`FocusScope`, `forward-focus`) |
| shortcuts, key releases, hold, press outside, pointer up wherever it ends | yes | partial | partial | partial |
| touch: kinetic scrolling, pages by drag, drag-to-set value, pinch, long press | yes | partial (touch scrolling) | partial | yes (`Flickable`, gesture handlers) |
| on-screen keyboard of the application, page that pans for the keyboard | yes | no | no | partial (virtual keyboard support) |
| files dropped in; internal drag and drop; rubber-band selection; files dragged out | partial (files out missing) | partial (files in, internal payloads) | partial (files in) | partial (`DragArea`, `DropArea`) |
| clipboard: text, files; native file chooser | yes (through the `Platform` trait and `Task`) | partial (text only; dialogs through `rfd`) | partial (text) | partial (text) |
| multiple windows, undocking a panel into its own window | yes | partial (viewports) | yes | yes |
| accessibility (AccessKit): roles, names, states, actions, per window; off at run time | yes (`accessibility` feature, off by default) | yes | no | yes |

### Themes, translations, tooling

| feature | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| theme tokens, built-in light, dark, neon and high contrast, theme files that extend one another, derived colors, following the system's dark mode, text scale, app zoom | yes | partial (`Visuals`, no tokens) | partial (`Theme`, `Palette`) | yes (palette, style) |
| translations (Fluent, pseudolocalization) | yes | no | no | yes (gettext) |
| hot reload: theme and node properties live, subsecond patching, rebuild with replay | yes | no | partial (third-party hot reload) | yes (live preview) |
| headless screenshots, tree dump, control by key or index, JSON-RPC and MCP | yes | partial (`egui_kittest`, `egui_mcp`) | partial (`iced_test`) | partial (testing backend, MCP element tree) |
| record and replay of messages, random input, UI explorer, mock services, parallel end-to-end scenarios | yes | no | partial (time-travel debugging) | no |
| screen comparison: reference screenshots, tree diff, frame colors, animation tapes, data_storer | yes | partial (snapshots) | partial | partial |

### Platforms

| platform | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| Linux x86_64 and aarch64 (X11, Wayland) | yes (real window tests under Xvfb and Weston, qemu aarch64) | yes | yes | yes |
| Windows | partial (cross-checked, no real window test) | yes | yes | yes |
| macOS | no (unverified; no OpenGL context there, only wgpu and the CPU renderer) | yes | yes | yes |
| web, mobile, microcontrollers | no (desktop first) | partial (web, mobile) | partial (web) | yes |

## 14. How each toolkit draws a frame

Goal: see where the CPU/GPU cost lies, where bugs can appear and what can be reused. Reliability as in 01 ([M] measured, [W] web, [K] from knowledge).

### egui [M]

- Loop: `eframe` (winit) -> `App::ui(&mut Ui)` built **every frame** from scratch -> `epaint` tessellation into triangle meshes -> backend (wgpu by default since 0.34 [W], glow optional).
- Layout: single-pass, a cursor in `Ui` (widgets take space in order), hence no "look-ahead knowledge" (hence the hacks with `Area`/two passes; `request_repaint()` = two passes).
- State: `Memory`/`ctx.data` keeps id -> state (scroll, focus, collapsing), `Id` from string hashes. Id collisions are a **runtime** error.
- Text: since 0.37 `harfrust` (shaping) + `skrifa` + `vello_cpu` (rasterizing glyphs into an atlas), grayscale AA, hinting is there.
- A11y: AccessKit always on since 0.34; custom widgets must call `response.widget_info(..)`, otherwise they are invisible to AccessKit and to tests.
- Cost: full window redraw; 0.2-1.6 ms of egui on a Cortex-A53, but on weak GPUs the GL driver dominates (~90% of the UI thread) - what counts is draw calls (1 per clip rect/texture change), uploads, repaint frequency.
- Tests: `egui_kittest` (headless harness, snapshots), `egui_mcp` (0.35, an inspection protocol reading the AccessKit tree of a running application and sending events) [W].

### iced [M]

- Elm: `State` + `Message` + `update` + `view -> Element`. Widgets implement the `Widget` trait (layout/draw/on_event/operate), the tree is diffed between frames.
- Renderer: `iced_wgpu` (GPU) or `iced_tiny_skia` (CPU; works without a GPU, but slower and with artifacts when scrolling). 0.14: reactive rendering (draw only when needed) [W].
- Text: `cosmic-text` (shaping, fallback, bidi). Variable fonts: bold needs a static Bold file [M].
- Subscriptions: `event::listen_with`, `time::every` - all time and input go through them.
- Operations on widgets (`widget::operation`, `selector`): the only way to do focus/scroll from outside.
- Big limitations [M]: `text_input` without `on_focus`, `scrollable` without mouse drag, no absolute layout.

### Slint [M]

- `.slint` -> Slint compiler (`slint-build`/macro) -> generated Rust (or an interpreter at runtime, a 1-2 s loop). Its own property engine with dependency tracking (reactive bindings, like signals).
- Layout: a constraint solver (min/preferred/max + stretch) at runtime.
- Renderers: FemtoVG (default, pure Rust, OpenGL), Skia, software (CPU, no GPU). Backends: winit, Qt, LinuxKMS, Android.
- Retained: redraw only of dirty regions (software/femtovg) - which is why idle is cheap.
- Compile cost: one huge generated file in one crate (44 MB for 111 `.slint` files), a serial rustc front end; LLVM only in release. Levers: the interpreter, `codegen-units=256` + `incremental` for the UI crate (300 s -> 40-50 s).
- Typing: enums/structs on both sides, callbacks with types. Errors: the Slint compiler gives file:line for UI errors before Rust even starts.

### GPUI [W]/[K]

- Zed: `gpui` (core), `gpui_platform`, backends: `gpui_wgpu` (shared wgpu), `gpui_macos` (Metal), `gpui_linux` (wayland/x11), Windows (Win32 + DirectWrite), `gpui_web` (experimental).
- Model: `Entity<T>` in `App`/`Context` (similar to Rc<RefCell> with a tracked borrow), `Render` returns a tree of `div()`s styled tailwind-like, built every frame, but with a layout/result cache.
- Text: native per OS (CoreText/DirectWrite/cosmic-text) - visual differences between OSes.
- No built-in text field: you copy an example of ~700-800 lines; `gpui-component` adds 75+ components [W].

### Xilem / Masonry / Vello / Parley [W]/[K]

- Linebender's layers: `Xilem` (reactive view, SwiftUI-like) -> `Masonry` (retained widget tree, passes: event, layout, paint, a11y) -> `Vello` (GPU compute 2D renderer; also `vello_cpu`, `vello_hybrid`) + `Parley` (text) + `AccessKit` + `winit`.
- Xilem 0.4.0 (2025-10-29) on crates.io; everything from 2026 (including the new layout) requires git main; surveys describe the state as alpha [W].
- First class: separation of passes and headless testability; the biggest advantage is the **modularity of the building blocks** (Vello, Parley, Taffy, AccessKit, kurbo, peniko used by many projects).

### Dioxus / Blitz [W]

- `rsx!` -> VirtualDom -> (desktop) a webview through wry OR (native) Blitz: Stylo (CSS from Firefox/Servo) + Taffy (flex/grid/block) + Parley + Vello. Dioxus 0.7 introduced Native; 0.8-alpha in progress; Blitz 0.3.0-alpha.6 (2026-06), "beta/pre-alpha, we do not recommend building applications".
- Advantage: CSS as the style language (AI knows it very well). Disadvantage: a huge CSS surface to implement, layout bugs (e.g. writing direction).

### Rune (anomalyco) [W]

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

### Shared building blocks (who uses what)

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

How egui and zelazo draw a frame, group by group, with the code of both: `docs/RENDERING_COMPARISON.md`.

## 15. What no toolkit has

Things every toolkit leaves to the application, so zelazo had to build them or still does:

- An on-screen keyboard, flick lists with Qt physics and a content shift above the keyboard [M]; zelazo has them.
- Pixel-exact layout in egui and iced (Slint has it); zelazo has it.
- A uniform error system with codes per step (none has it; Slint has the best compile errors of its DSL); zelazo has `Diagnostic` codes.
- Damage tracking and partial repaint in egui (there is only a hack); zelazo has damage regions on every renderer.
