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
| **zelazo** | own core built from blocks: IR (a tree of nodes with ids), taffy, parley, display list; widgets as functions returning `Element` | vello_cpu (reference CPU), wgpu (one instanced pass) and glow (OpenGL ES 2.0/3.0, OpenGL 3.3), both GPU renderers verified against the CPU | desktop-first, testable by AI (`tree.json`, screenshots, control by `id`), large lists, editors, many video streams |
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
| date_picker, time_picker, color_picker | ✓ (`time_picker`: boards of hour and minute buttons) | ✓ colour, no date in the core | none | ✓ DatePicker, TimePicker | gpui-component | none |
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

- **Without a GPU** (container, CI): zelazo has a CPU renderer (`ZELAZO_RENDERER=cpu`, chosen by itself when no adapter works) and a software adapter last in the wgpu plan (lavapipe, WARP on Windows; `ZELAZO_GPU_SOFTWARE=1` takes only it); the benchmark matrix covers `cpu`, `lavapipe`, `gl-software` (performance file).
- **Required by wgpu**: Vulkan 1.1+ or GL ES 3.0+/GL 3.3+ (API table in the performance file); a GL ES 2 driver (Vivante GC2000, i.MX6) is **not enough** for wgpu, while zelazo's glow renderer, egui glow and Slint femtovg work.
- **Windows and macOS**: no additional libraries (DX12 and Metal are part of the system); zelazo on Windows is tested (CI on WARP, `just test-window-windows` on a real desktop), on macOS unverified.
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
| RTL | base direction per subtree (`ViewCx::directed`): text bidi by it, `Start` at the right, `row` reversed; caret hit-testing and marks accept falling offsets of right-to-left runs (never seen with a real RTL font, `TODO.md` Verify); no bidi cursor movement | no [K] | no [K] | text bidi only [K] | no [K] | partial [K] |
| icon theming | SVG as a mask tinted by `foreground` (`SvgSource::new`, `.colors()` keeps file colors) | `Image::tint` | svg `Style` color [K] | `colorize` on `Image` | icon color via text color [K] | `Glyphs` icon set in the kit |
| custom widgets with the theme | yes: same tokens; app tokens as constants (with a test that both themes define them) | read `ui.visuals()` | implement `Catalog` for the theme | read `Palette` | read `cx.theme()` | read the kit |
| tests and screenshots per theme [M] | theme is an axis of screen keys (`screen__state__theme`), `tools/visual/screens.json`, gallery swept in every theme, `monkey` and the explorer switch themes, `dark_tokens.json` snapshot | manual (kittest per theme) | manual | manual | manual | manual |


What zelazo's theming is missing, by usefulness for a desktop app and a device touch application:

1. A per-widget size (gpui-component's `Size` xs/sm/md/lg): the stock control heights, paddings, mark and switch sizes, table and tree rows are `space.*` tokens (a touch theme sets 48 px targets), and only a table and a tree take their own row height.
2. The OS dark/light setting on Linux needs the `system-preferences` feature of `zelazo-shell` (zbus, off by default like `accessibility`); winit does not report it there, and without the feature `--theme system` stays on the dark theme. Following it is there: `Task::follow_system_theme(light, dark)`, `--theme system`, winit `ThemeChanged` on Windows and macOS, the portal's `color-scheme` on Linux.
3. Container colors (a weaker fill of each role for a banner or a chip, as Material's `*_container`); `secondary`, `info`, the `on_` text color of every role and `ButtonKind::Danger` are there.
4. A `-focused` color variant (focus is only the ring), and the disabled marks of the checkbox and switch, still picked in widget code; `-disabled` and `-selected` variants are there.
5. The OS accent color as a seed (Slint, egui): `ViewCx::system_accent` gives the portal's `accent-color` (Linux, `system-preferences`), the DWM accent of Windows (`reg query`) or the `AppleAccentColor` of macOS (`defaults`), the last two read once at start, `Theme::with_accent(color)` derives the hover, pressed, `on_accent`, focus ring and selection colors from a seed (an application applies the OS accent with it); `Task::set_theme_choice(ThemeChoice::system(light, dark).following_accent())` makes the theme follow the OS accent (and its changes) by itself. Colors derived from a seed in OKLCH are there (`shades`, `lighter`, `mix`, ...).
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
| rich text (bold, italic, code, links in one paragraph) | partial (`rich_text`: words as nodes in a wrapping row; no selection across words) | partial (`RichText`) | partial (`rich_text`) | yes (`StyledText`) |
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
| clipboard: text, files; native file chooser | yes (through the `Platform` trait and `Task`; `zenity`, `kdialog`, with the `file-portal` feature the desktop portal; on Windows the common dialogs through `powershell.exe`) | partial (text only; dialogs through `rfd`) | partial (text) | partial (text) |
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
| films from a script: variants side by side, captions, MP4 (`--film`) | yes | no | no | no |

### Platforms

| platform | zelazo | egui 0.37 | iced 0.14 | Slint 1.18 |
| --- | --- | --- | --- | --- |
| Linux x86_64 and aarch64 (X11, Wayland) | yes (real window tests under Xvfb and Weston, qemu aarch64) | yes | yes | yes |
| Windows 10 and 11 (MSVC) | yes (CI with tests on WARP; a real window test on the desktop with DirectX 12, Vulkan, GL, WARP and the CPU: Unicode, AltGr and dead keys, the clipboard, wheel, a dragged border, minimize, maximize, monitors at 100% and 150% with the window moved and dragged between them, the file chooser; glow has no WGL context, so it is refused there) | yes | yes | yes |
| Linux console without a compositor (DRM/KMS, framebuffer) | partial (`zelazo-kms`: the CPU renderer on `/dev/fb0` of an i.MX6, turned as weston's `transform`, libinput; one buffer, no control protocol, its DRM/KMS output not run on hardware yet) | no | no | yes (LinuxKMS backend) |
| macOS | no (unverified; no OpenGL context there, only wgpu and the CPU renderer) | yes | yes | yes |
| web (wasm32 in a browser page) | partial (wgpu on WebGPU, else WebGL 2, or the CPU renderer into a canvas (`?renderer=cpu`) through winit and softbuffer: mouse, touch, wheel, keyboard, composition and soft keyboard text, clipboard, resize, scale; no file dialogs, the control protocol only as `window.zelazoRequest`; `just web-test` in headless Chromium) | partial (web) | partial (web) | yes |
| mobile, microcontrollers | partial (Android through the gallery APK on an emulator, no iOS, no microcontrollers) | partial (mobile) | no | yes |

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

How egui and zelazo draw a frame, group by group, with the code of both: `docs/COMPARISONS.md`.

## 15. What no toolkit has

Things every toolkit leaves to the application, so zelazo had to build them or still does:

- An on-screen keyboard, flick lists with Qt physics and a content shift above the keyboard [M]; zelazo has them.
- Pixel-exact layout in egui and iced (Slint has it); zelazo has it.
- A uniform error system with codes per step (none has it; Slint has the best compile errors of its DSL); zelazo has `Diagnostic` codes.
- Damage tracking and partial repaint in egui (there is only a hack); zelazo has damage regions on every renderer.

## Rendering: egui 0.37 (eframe, glow) and zelazo, side by side

A reference for comparing how egui and zelazo turn application state into pixels, group by group, so the strengths and weaknesses of each technique can be checked without re-reading both code bases. Every group has the same sub-headings on both sides: what it does, where (file:line), cost per frame, strengths, weaknesses on weak GPUs (i.MX6, Vivante GC2000, GLES2), and knobs. egui paths are relative to `~/.cargo/registry/src/index.crates.io-*/`; zelazo paths are relative to this repository at the commit named below. The file:line references go stale as the code changes; the mechanisms change slowly.

Measured on a device (i.MX6QP, glow GLES2, an egui port and a zelazo port of a device application, mock backend, a device benchmark script):

| | egui | zelazo |
|---|---|---|
| list of 400 rows scrolled | 29 fps, 55% app CPU | 31-33 fps, 64-66% app CPU (same CPU per frame) |
| spinner | 30 fps, 11% app CPU | 30 fps, 18-19% (view rebuilt each frame), 12% with `Polyline::spinning` |
| first frame | 0.21 s | 0.87 s (before the program binary cache and lazy fonts) |
| peak RSS | 36 MiB | 45-49 MiB |

### Overview

#### egui

Source-grounded cheat sheet. Paths are relative to `~/.cargo/registry/src/index.crates.io-*/`; `egui-0.37.0/src/context.rs:2128` means that crate, that file, that line. Facts are from the sources unless marked "guess" or "(from a device application)". "the device application" = a 150-screen egui port of a device UI, running on i.MX6QP (Vivante GC2000+, GLES2, weston, 1024x1280, 4x Cortex-A9) with `eframe` features `default_fonts, glow, x11, wayland` only (no wgpu, no accesskit by default, no system fonts).

Measured on the device (i.MX6, glow GLES2, an egui port and a zelazo port of a device application): list of 400 patients scrolled 29 fps at 55% app CPU; spinner 30 fps at 11% app CPU; first frame 0.21 s; peak RSS 36 MiB.

One frame of eframe glow, in order (`eframe-0.37.0/src/native/glow_integration.rs:628-990`):

1. winit delivers `RedrawRequested` -> `run_ui_and_paint` (`eframe-0.37.0/src/native/run.rs:420`).
2. `egui_winit.take_egui_input` collects queued events into a `RawInput`, sets `time` (`glow_integration.rs:689-697`).
3. `Options::begin_pass` early, `App::clear_color`, then `glClear` of the whole surface before the UI runs (single viewport) (`glow_integration.rs:762-806`).
4. `Context::run_ui` -> 1 or 2 passes of `begin_pass` / `App::logic` + `App::ui` / `end_pass` (`egui-0.37.0/src/context.rs:1080-1146`, `eframe-0.37.0/src/native/epi_integration.rs:349-363`). `end_pass` takes the font atlas delta and all texture deltas and drains the layers into one `Vec<ClippedShape>` (`context.rs:3149-3170`, `egui-0.37.0/src/layers.rs:236`).
5. `Context::tessellate(shapes)` -> `Vec<ClippedPrimitive>` on the UI thread (`glow_integration.rs:861`, `context.rs:3358-3398`).
6. `Painter::paint_and_update_textures`: upload texture deltas, then per primitive scissor + 2x `glBufferData` + `glBindTexture` + `glDrawElements`, then free textures (`egui_glow-0.37.0/src/painter.rs:356-506`).
7. Optional screenshot `glReadPixels`, `window.pre_present_notify()`, `swap_buffers` (no damage) (`glow_integration.rs:897-950`).
8. `check_redraw_requests` sets `ControlFlow::WaitUntil(next)` or `Wait` (`run.rs:205-300`).

---

#### zelazo

Source state: zelazo HEAD `98ef9fc` (2026-11-18, "SVG: SvgAssets::add_lazily ..."). All paths are relative to the repo root; `file:line` refers to that commit (that commit is no longer in the history, so treat line numbers as approximate and search by name). Device numbers are from i.MX6QP / Vivante GC2000+ / glow GLES2 / weston fbdev+g2d, a device application in zelazo vs egui, from an internal measurement log unless stated. Guesses are marked "(guess)".

One-paragraph map: `App::view(&ViewCx) -> Element<Msg>` is rebuilt eagerly after every message (`crates/zelazo-app/src/runtime.rs:596-606`) into an IR `Node` tree plus a handler map. When the window draws, `Harness::render_frame` (`crates/zelazo-test/src/render.rs:73-296`) lays the tree out with taffy and a between-frames `LayoutMemory`, builds a `DisplayList` of `Arc<Command>` with `SceneMemory` (unchanged nodes keep their `Arc`), scales it, lets the `Animator` recolor/turn it, diffs it against the previous list into damage rectangles, and hands an `Arc<DisplayList>` plus a media snapshot to the render thread. There the glow (or wgpu) renderer turns commands into 80-byte quads (`Instance`), keeps quads of commands whose `Arc` did not change, uploads changed ranges, cuts the quads into runs of one shader class and texture (one draw call each), draws them into a persistent frame texture (only the damaged regions, scissored), then copies the damaged part of that texture to the window back buffer and swaps with damage. The CPU path (tiny-skia) repaints the damaged regions of a kept frame instead.

### G1 Frame scheduling

**Comparison:** egui: frames only on input or request, but `request_repaint()` costs two frames and Wayland pacing comes only from frame callbacks. zelazo: frames only on change, one frame in flight on a render thread, no frame cap. Neither wins outright; zelazo renders more frames per second at the same CPU per frame, so per second it costs more.

#### egui

**What it does**
- No continuous loop. A frame runs only on `RedrawRequested`, which eframe asks for via `window.request_redraw()` when a window's scheduled repaint time has passed (`run.rs:205-233`). The event loop otherwise sleeps in `ControlFlow::Wait` / `WaitUntil(earliest scheduled repaint)` (`run.rs:286-300`).
- Input: every winit event that egui-winit marks `repaint: true` (mouse/touch/keys/wheel/cursor moved/resize/focus...) returns `EventResult::RepaintNext` (or `RepaintNow` on resize) and schedules a redraw at `Instant::now()` (`egui-winit-0.37.0/src/lib.rs:351-600`, `glow_integration.rs:1110-1118`, `run.rs:141-151`). A pointer move alone repaints the whole window, hovered widget or not.
- App/egui requests: `ctx.request_repaint()` = `request_repaint_after(0)` which sets `outstanding = 1` -> TWO passes: one now, and at the start of that pass `begin_pass_repaint_logic` sees `outstanding == 1`, decrements it and requests another immediate repaint (`context.rs:102-127`, `context.rs:139-147`, comment "Each request results in two repaints, just to give some things time to settle"). `request_repaint_after(d > 0)` repaints once (`context.rs:148-153`).
- Requests reach the loop through `set_request_repaint_callback` -> `EventLoopProxy::send_event(UserEvent::RequestRepaint { when: now + delay, cumulative_pass_nr })` (`glow_integration.rs:367-379`), so they work from any thread. A request whose pass number is older than the current pass-1 is dropped as stale (`run.rs:357-389`). `ViewportOutput::repaint_delay` is ignored by eframe glow; the callback is the only path (`glow_integration.rs:1569`).
- Timers: none of its own besides `WaitUntil`; `request_repaint_after(d)` is the timer. A still pointer generates no events, so holds/timeouts need an explicit `request_repaint_after`.
- Vsync / swap interval: X11/EGL `SwapInterval::Wait(1)` if `glow_options.vsync` (default `true`); on Wayland always `DontWait` (interval 0) and pacing comes from winit holding `RedrawRequested` until the compositor's frame callback, armed by `window.pre_present_notify()` before swap (`glow_integration.rs:1186-1200`, `glow_integration.rs:939-949`). If a redraw does not arrive within 250 ms (hidden window, no frame callbacks) eframe runs the app logic only (`run.rs:36`, `run.rs:262-283`).
- Startup: `ViewportRepaintInfo::default()` has `outstanding: 1`, so the app always paints at least 2 frames at start (`context.rs:376-388`).

**Where**: `egui-0.37.0/src/context.rs:102-188` (repaint logic), `:2128` `request_repaint`, `:2179` `request_repaint_after`; `eframe-0.37.0/src/native/run.rs:111-300,348-432`; `glow_integration.rs:367-379,1000-1118`; `egui-winit-0.37.0/src/lib.rs:351-600`.

**Cost per frame**: every frame is a full frame (G2-G9 all rerun for the whole window). Idle cost is zero (thread blocked in `Wait`). A tap = touch-down frame + touch-up frame; any `request_repaint()` in a pass adds 2 more; a widget animation adds a frame per display refresh until it settles.

**Strengths**: true idle at 0% CPU; repaint requests are thread-safe and coalesced (only the earliest time is kept, `run.rs:153-160`); Wayland pacing by frame callbacks, no blocking swap.

**Weaknesses / pitfalls on weak GPUs**
- `request_repaint()` = 2 frames. A 30 fps source that calls it per frame costs 60 frames/s (from a device application: use `request_repaint_after(Duration::from_millis(1))`, it paints once).
- Stock `Spinner` calls `ui.request_repaint()` every frame (`egui-0.37.0/src/widgets/spinner.rs:40`), animated `ProgressBar` too (`widgets/progress_bar.rs:132`): the whole window runs at display rate while visible.
- Cursor motion repaints the whole window; on a touch panel only real touches matter, but a stray hover/mouse device costs full frames.
- (from a device application) a busy indicator shown for every short REST request kept the device at ~30 full frames/s; fix: show after 250 ms, keep 400 ms, return "wake me in X" and `request_repaint_after(X)`.

**Knobs**: `ctx.request_repaint_after(d)` / `request_repaint_after_secs`; `request_repaint_of(viewport)`; `NativeOptions::glow_options.vsync` (ignored on Wayland); `Options::repaint_on_widget_change` (default `false`, compares widget rects and repaints on change, `context.rs:3212-3218`); `NativeOptions::run_and_return`. (from a device application) own spinner with `request_repaint_after(33 ms)`, `request_repaint_after(remaining)` for long press / key repeat / timeouts, `request_repaint_after(1 ms)` from the camera thread.

#### zelazo

**What it does**
- winit 0.30 event loop, `ControlFlow::Wait` when idle: zero frames, zero CPU (`crates/zelazo-shell/src/window.rs:262-282`). The only wake-ups without input are: the next app timer (`Task::after`), a held press repeating, a `ViewCx::hovered_for` deadline, the next animation step, caret blink; they become `ControlFlow::WaitUntil` (`window.rs:271-279`, `crates/zelazo-shell/src/session.rs:137-143`).
- After every input, task result, protocol request or frame report the handler calls `request_frame_if_needed` (`window.rs:87-117`): `request_redraw()` only if `Session::needs_frame()` (`session.rs:274-278`: pending wheel, `Harness::needs_frame` = dirty / no frame yet / undelivered damage / animation due, `crates/zelazo-test/src/harness.rs:234-236`, or new video frames) and no frame is in flight.
- On `RedrawRequested` (`window.rs:248-255`) `frame::build` (`crates/zelazo-shell/src/frame.rs:115-149`) runs the whole pipeline on the window thread (`Session::scene` -> `Harness::take_damage` -> `ensure_frame` -> `render_frame`) and returns `None` when nothing changed and the window is not stale (no frame presented). Otherwise the `Frame` (Arc list, media snapshot, damage, overlay) goes to the painter.
- Render thread `zelazo-render` (`crates/zelazo-shell/src/render.rs:23-50`): at most one frame in flight; its report comes back as `ShellEvent::Frame`, and only then is the next frame requested (`window.rs:301-316`, `crates/zelazo-shell/src/window/paint.rs:68-105`). Timers are held while a frame is owed (`Runtime::hold_timers`, `window.rs:110-125`) so a slow view cannot starve drawing.
- Vsync: glow never sets a swap interval, so EGL's default (normally 1) applies (`crates/zelazo-gpu/src/gl/context.rs:139-163`, no `swap_interval` call anywhere); wgpu uses `surface.get_default_config` (`crates/zelazo-shell/src/wgpu_painter.rs:59-61`, FIFO by default). The swap blocks the render thread, not the window thread.
- Input coalescing: wheel deltas are summed per pointer position and applied once before the next frame or input (`session.rs:62-64, 97-103, 221-236`); pointer moves that stay over the same hovered node do nothing unless the view read the pointer (`session.rs:159-180`).
- How many frames a click costs: press -> `update` + view rebuild + frame (pressed look); release -> `update` + rebuild + frame. So 2 frames minimum, plus 16 ms frames of colour transitions for nodes with a `motion` style (`crates/zelazo-scene/src/animate.rs:15`), plus a hover frame if the pointer entered a node.

**Where** `crates/zelazo-shell/src/window.rs`, `window/paint.rs`, `render.rs`, `frame.rs`, `session.rs`; `crates/zelazo-test/src/harness.rs:234-258, 414-428`.

**Cost per frame** Fixed per-frame bookkeeping on the window thread is O(commands) even when little changed (see G10). Event handling itself is cheap; the view rebuild happens at message time, not at frame time.

**Strengths** True idle (no polling, no repaint loop); one frame in flight keeps latency at one frame; frame production overlaps with the previous swap thanks to the render thread; timers cannot starve frames; wheel bursts collapse into one frame.

**Weaknesses / pitfalls on weak GPUs** The pipeline up to the display list runs on the window thread, so view+layout+scene time adds directly to input latency; the render thread only overlaps GPU submission and swap. Eager rebuild per message means N messages between two frames cost N view builds (task results of one pump are batched, `runtime.rs:506-539`, events are not). No frame pacing or "skip if late" logic: zelazo renders as many frames as the swap allows (33 fps vs egui 29 fps on the list scroll), which is why total CPU is higher even at per-frame parity (1.90 vs 1.89 % CPU per frame).

**Knobs** `WindowOptions::single_thread` / `ZELAZO_RENDER_THREAD=0` (paint on the window thread, `window.rs:181`); `WindowOptions::frozen_clock` / `ZELAZO_CLOCK=frozen`; `caret_blink: CaretBlink::Steady` / `ZELAZO_CARET_BLINK=0` (no blink wake-ups); no knob for swap interval or a frame-rate cap (none; the spin `steps` and the 16 ms animator step are the only rate limiters).

### G2 Building the UI per frame

**Comparison:** egui reruns all app code every frame (cheap per widget, scales with what is on screen). zelazo rebuilds the view only after a message and moves unchanged subtrees, so it wins when nothing in the app changed (scroll, hover, spin) and loses when a message forces a big view to rebuild.

#### egui

**What it does**
- Immediate mode: every pass calls `App::logic(ctx)` then `App::ui(ui)` on a fresh root `Ui` (`epi_integration.rs:349-363`, `eframe-0.37.0/src/epi.rs:170,185`). The app's code for every visible widget runs every frame; widgets paint shapes directly into per-layer `PaintList`s as they are created (`egui-0.37.0/src/painter.rs:213-235`, `layers.rs:127`). No widget tree is kept.
- Identity across frames: `Id` = 64-bit hash (ahash with fixed seeds) of a source, or parent `Id` salted (`egui-0.37.0/src/id.rs:66-125`). Auto ids come from the parent id + a counter, so they shift if earlier siblings appear/disappear (`ScrollArea::show_rows` calls `skip_ahead_auto_ids` to keep them stable, `containers/scroll_area.rs:1112`).
- Interaction uses the previous pass's widget rects (`viewport.prev_pass.widgets`), swapped at end of pass (`context.rs:3234`).
- State: `Memory` (focus, areas, popups, `data: IdTypeMap` for temp/persisted values per `Id`) lives in the `Context`. `IdTypeMap` entries are not garbage-collected by use; widget state stays until removed (`egui-0.37.0/src/util/id_type_map.rs`). Focus is dropped if the focused id is not seen in a pass (`memory/mod.rs:642-650`). Layers that received nothing are freed (`layers.rs:250`).
- `FrameCache` (`cache/frame_cache.rs:38-42`) is the user-facing memo cache: entries not used in a frame are evicted.
- AccessKit: when enabled, a node tree for the whole UI is built every pass (`context.rs:570`, end of pass `context.rs:3180-3200`).

**Where**: `egui-0.37.0/src/context.rs:459` (`ContextImpl::begin_pass`), `:950` `run_ui`, `:3149-3240` `end_pass`; `ui.rs:944` `interact`, `:1276-1389` allocation; `id.rs`; `memory/mod.rs:811-823`.

**Cost per frame**: all app code + widget code for everything the app chooses to show (O(widgets shown)); a hash per widget id; shape construction for everything painted (culling only happens later in the tessellator). (from a device application) the egui pass is 0.15-0.85 ms on an i.MX8 A53 for real screens; app + egui code is only ~10% of UI-thread samples on the i.MX6, the GL driver ~90%.

**Strengths**: no retained tree to keep in sync; trivially consistent with app state; screen transitions are instant because nothing is loaded or compiled (from a device application: Settings 30 ms in egui vs 1000 ms in Qt on an i.MX6).

**Weaknesses / pitfalls on weak GPUs**: work scales with what is built, not with what changed; a list that builds all rows costs all rows every frame (see G11); AccessKit tree per frame is CPU cost on a Cortex-A9 (from a device application: enable it only while a test driver needs it, `ctx.enable_accesskit()`).

**Knobs**: `Options::max_passes`, `warn_on_id_clash`, `Id::unique`/`with`, `ui.is_rect_visible(rect)` to skip building invisible parts (`ui.rs:693`), `ctx.enable_accesskit()`, eframe feature `accesskit`.

#### zelazo

**What it does**
- Retained-tree, Elm-style: `App::update(msg) -> Task`, `App::view(&ViewCx) -> Element<Msg>` (`crates/zelazo-app/src/runtime.rs:27-33`). `Runtime::apply` = `update` then `rebuild` immediately (`runtime.rs:596-606`). `build_views` (`runtime.rs:698-724`) loops up to 3 times when a view's scroll request moved an offset.
- `ViewCx::with_ui` (`crates/zelazo-app/src/cx.rs:202-223`) clones the UI store maps (scroll offsets, scroll requests, carets) into fresh `Arc`s for every build and resets the "what did the view read" flags; reads are tracked (`pointer_over`, `is_hovered`, `scroll`, `viewport`, `size`, focus/caret) so only views that read something are rebuilt when it changes (`cx.rs:225-260`, `Runtime::sync_view` `runtime.rs:663-669`).
- `Element::build` (`crates/zelazo-app/src/element.rs:578-615`) splits into `Node` (IR) and `Handlers` (`FxHashMap<(NodeKey, EventKind), Handler>`, `crates/zelazo-app/src/handlers.rs:8-16`).
- Identity: every node has a `NodeKey` (inline up to 22 bytes, else `Arc<str>`, `crates/zelazo-ir/src/key.rs:8-40`); keys identify nodes for layout memory (by pre-order index + key hash), scene memory, diff (key + part), animator, hit tests, protocol and AccessKit.
- `ViewCx::memo(key, deps, build)` (`crates/zelazo-app/src/memo.rs`): a subtree built from the same `deps` hash (SipHash) is moved out of the previous tree by child-index path, with its handlers (`memo.rs:156-200`); the memo marks produce `TreeChanges::Nodes` (`memo.rs:118-154`). Without memos (or when the node count changed) the runtime reports `TreeChanges::All` and later stages compare digests themselves.
- The previous tree is dropped on a `zelazo-discard` thread (queue of 2) because freeing thousands of nodes cost ~10% of a frame (`memo.rs:72-87`).
- State storage: app state in the `App`; widget/UI state (`UiStore`: scroll offsets, focus, carets, hover, pressed, IME composition) in the runtime (`crates/zelazo-app/src/ui.rs`).

**Where** `crates/zelazo-app/src/{runtime.rs,cx.rs,element.rs,memo.rs,handlers.rs,ui.rs}`.

**Cost per frame** A frame without messages builds no view. A message rebuilds the whole view (allocating every `Node`, `String` text, `Style`, handler closure) unless subtrees are memoized. On the device, host profile of the spinner before `Spin`: view 258k Ir/frame out of ~1M (port's `busy_indicator` with `format!` keys and tokens); list first frame: view 58 ms for 400 rows.

**Strengths** Frames without messages (scroll, hover, animation, video) skip the view entirely; read tracking avoids rebuilds on pointer moves; memo gives subtree reuse with exact change marks; tree free off-thread.

**Weaknesses / pitfalls** Without `memo` every message is a full rebuild of all nodes plus a full digest comparison downstream; a non-virtual list of 400 rows is 400 rows of nodes per message. `with_ui` clones `BTreeMap`s per build. Handlers are boxed closures in a hash map rebuilt per build. Eager rebuild per event, not per frame.

**Knobs** `ViewCx::memo`; `virtual_list` / table / tree_view (build only visible rows); `ViewCx::scroll` read only where needed (it forces a rebuild on scroll); `Runtime::override_node` forgets all memos.

### G3 Layout

**Comparison:** egui has no layout engine: one cursor pass with sizes from the previous frame (sometimes a discard pass). zelazo runs taffy with between-frame memory. egui is cheaper and less exact; zelazo is exact and costs more per changed node.

#### egui

**What it does**
- No layout engine. A `Ui` has a `Layout` (direction, alignment) and a `Placer` cursor; each widget measures itself (text via galley) and calls `allocate_space` / `allocate_exact_size`, which advances the cursor (`ui.rs:1276-1389`, `placer.rs:152`, `layout.rs:674`). Single pass, top-down, greedy.
- Sizes that depend on later content come from the previous frame: `Area` stores its size in memory and does an invisible sizing pass when unknown (`containers/area.rs:32,482`); `Grid` remembers column widths (`grid.rs:15-52`).
- Multi-pass: `ctx.request_discard(reason)` makes `run_ui` throw away the pass output and run again, up to `Options::max_passes` (default 2) (`context.rs:1093-1132`, `:2321`, `memory/mod.rs:345`). Used by a new `Grid` (`grid.rs:468`), `Aligned` on size change (`containers/aligned.rs:95`), `Resize` sizing pass (`containers/resize.rs:286`). Shapes of discarded passes are not painted, but the whole UI code runs twice. A warning is logged if it happens many frames in a row (`context.rs:3131-3140`).

**Where**: `egui-0.37.0/src/ui.rs`, `placer.rs`, `layout.rs`, `context.rs:1080-1146`.

**Cost per frame**: O(widgets built), done every pass, interleaved with G2; nothing cached between frames except remembered sizes and galleys.

**Strengths**: very cheap, predictable, no constraint solving.

**Weaknesses / pitfalls**: no flex/grid solver; centering or sizing by content needs the previous frame or a discard pass (one-frame jitter or double CPU cost); (from a device application) a pixel-exact look-alike of another design ends up as hand-computed `Rect`s in named constants.

**Knobs**: `Options::max_passes`; `UiBuilder::sizing_pass()`; `Ui::is_sizing_pass()`; `ctx.will_discard()`.

#### zelazo

**What it does**
- taffy 0.16 (flex, block, grid) run on zelazo's own tree type (`crates/zelazo-layout/src/tree.rs`), f64 edge rounding and scroll offsets applied at placement (`layout_window_scrolled`, `crates/zelazo-layout/src/engine.rs:34-42`).
- `layout_frame` (`engine.rs:75-93`): flatten to pre-order (`memory.flatten`, skipping reads of unchanged childless nodes, `crates/zelazo-layout/src/remember.rs:89-110`), `find_changes` (`crates/zelazo-layout/src/changes.rs:36-73`: per marked node a `Content {key hash, Node::digest, children}`; equal shape -> `Nodes(marks)`, different count -> `Spliced` run by key prefix/suffix, else `All`), `solve` (`remember.rs:228-307`), `place` -> `assemble` (`crates/zelazo-layout/src/assemble.rs:55-99`).
- `solve`: reuse kept taffy tree when epoch (theme revision, text engine id, fonts revision, `crates/zelazo-test/src/render.rs:66-71`) and viewport are the same; `update` (`remember.rs:350-420`) sets styles of changed nodes and marks dirty only leaves whose measured answer can differ: `MeasureKey::Text(hash of text+typography+overflow)`, `MeasureKey::Always` for other measured leaves unless `Measure::answers_from_the_node()` (`crates/zelazo-layout/src/measure.rs:33-39`, true for `TextMeasure` and `EstimateMeasure`); a changed leaf is re-asked its previous questions (`tree.answers_as_before`) and stays clean when the answers match ("same room").
- Settled leaves (box size known from a definite size or px style) are asked `Measure::measure_settled` (`engine.rs:218-226`, `measure.rs:19-31`): text answers box width + line height without shaping (commit 0b57297: list first-frame layout 99 -> 29 ms).
- `assemble::place_touched` (`assemble.rs:207-302`) places again only nodes that moved, were marked, have a scroll range, or whose parent handed down a change (clip, layer, context, path); paint order / key index / scrolling lists are rebuilt only when needed and shared via `Arc`.
- Multi-pass: up to `VIEWPORT_ROUNDS = 3` relayouts when the view reads `viewport`/`size` (`crates/zelazo-test/src/render.rs:35-37, 121-128`) and up to `REVEAL_ROUNDS` for focus reveal scrolling (`render.rs:129-141`).

**Where** `crates/zelazo-layout/src/{engine,remember,changes,assemble,place,answers,tree,measure}.rs`; driven from `crates/zelazo-test/src/render.rs:93-146`.

**Cost per frame** No change: flatten O(nodes) + `find_changes` early-out (`changes.rs:37-39`). Changed text: digest of marked nodes, taffy re-solve of the dirty spine. Scroll: no solve, but every descendant of the scrolled node is placed again (O(rows): `place_touched` ~650k Ir/frame for ~400 rows). Spinner after 75a5310: layout 279M -> 143M Ir over 882 frames (host callgrind).

**Strengths** Real incremental layout with exact change detection; answer memoization stops dirty propagation for leaves whose size did not change; settled-leaf shortcut; f64 placement exact for huge scroll ranges.

**Weaknesses / pitfalls** Scrolling a non-virtual container re-places all its descendants every frame (and then repaints all of them in the scene, G10/G11). `Layout` keeps `Arc<NodePath>` per node and an `FxHashMap<NodeKey, usize>`; first frames are allocation heavy (list first frame layout 29 ms on i.MX6 after the fix). Viewport-reading views can cost up to 3 layouts per frame.

**Knobs** `ZELAZO_LAYOUT_MEMORY=0` (layout and scene from scratch each frame, `render.rs:88-92`); `Measure::answers_from_the_node` for custom measures; px sizes on leaves to hit the settled path; `Raster::Checked` (tests) also lays out from scratch and compares (`render.rs:115-120`).

### G4 Text

**Comparison:** Both shape and rasterize with skrifa-based stacks and cache laid out text. egui caches galleys with ready meshes and drops the whole atlas above 80%; zelazo has an R8 2048 atlas (4x smaller per glyph than egui RGBA) and two-generation caches. zelazo wins on memory; egui is cheaper once text is laid out because its galley already is geometry.

#### egui

**What it does**
- Fonts: bundled `epaint_default_fonts` (Ubuntu-Light, Hack, egui-icons, emoji fonts) under feature `default_fonts` (`epaint-0.37.0/src/text/font_definitions.rs:121-165`); system fonts through a `FontProvider` (eframe feature `system_fonts`, on by default, `NativeOptions::system_font_fallback`) (`epaint-0.37.0/src/text/font_provider.rs:29-34`). Parsed with `skrifa`; `Fonts` is created lazily at the first `begin_pass` (`context.rs:583-648`).
- Shaping: `harfrust` (Rust port of HarfBuzz), `ShaperData` cached per face (`text/font_face.rs:332-410`, `text/text_layout.rs:223-260,518-600`).
- Line breaking: egui's own `RowBreakCandidates` (whitespace, CJK/kana, fallback anywhere), not UAX #14 (`text_layout.rs:739-812,1385-1450`).
- Galley = laid-out text including a ready `Mesh` per row (glyph quads, 4 vertices / 2 triangles per glyph, positions snapped to physical pixels) built at layout time (`text_layout.rs:1184-1330`). The tessellator later only copies those vertices and offsets them (`epaint-0.37.0/src/tessellator.rs:2228-2375`).
- Galley cache: key = hash of the whole `LayoutJob` (text, sections, fonts, colors, wrap) + `pixels_per_point` (`text/galley_cache.rs:66`). Entries not used during the previous pass are evicted in `flush_cache` at `begin_pass` (`galley_cache.rs:250-256`, `fonts.rs:187-189`). Multi-line text with `\n` is cached per paragraph (`galley_cache.rs:138-262`). One cache per viewport (`fonts.rs:22-35`).
- Glyph rasterization: on first use of (face, glyph, ppp, scale, subpixel bin, variation location) (`text/glyph_atlas.rs:140-175` key, `:274-320` allocate). Outline drawn by `skrifa` (hinted with a `HintingInstance` if `TextOptions::font_hinting`, default `true`; the instance is reconfigured whenever size/location/target changes), filled by `vello_cpu` into a new `RenderContext` + `Pixmap` per glyph (`text/font_face.rs:96-176`).
- Subpixel positioning: horizontal only, 4 bins (0, 0.25, 0.5, 0.75 px), so one glyph can occupy 4 atlas slots; disabled for CJK and color glyphs (`glyph_atlas.rs:75-133`, `:286-295`).
- Antialiasing: grayscale coverage only (no LCD/subpixel AA). Coverage -> alpha via `FontColorTransferFunction` (default `TwoCoverageMinusCoverageSq`, light-mode default `Off`) (`epaint-0.37.0/src/image.rs:370-398`).
- Atlas: `TextureAtlas` of `Color32` = RGBA8 premultiplied, 4 bytes per texel even for grayscale glyphs (`texture_atlas.rs:60-79`). Width = `max_texture_side` from the backend (egui_glow reports `GL_MAX_TEXTURE_SIZE`, `egui_glow-0.37.0/src/painter.rs:167`; eframe passes it to egui-winit, `glow_integration.rs:338-343`), capped at 16384; initial height 32 (`glyph_atlas.rs:220-227`). Shelf packer, 1 px padding (`texture_atlas.rs:220-263`). Growth doubles the height and marks the whole atlas dirty -> full re-upload (`texture_atlas.rs:250-251,266-279`). Pixel (0,0) is white (used by all untextured shapes) and pre-rasterized discs of radius 0.5..8 px live in it (`texture_atlas.rs:94-137`).
- Eviction: none per glyph. When the atlas is more than 80% full, at the next `begin_pass` the whole atlas and all galley caches are cleared and everything is re-rasterized (`fonts.rs:177-190`). On overflow inside a frame it restarts at 1/3 height and overwrites (`texture_atlas.rs:243-249`).
- Upload of new glyphs: `take_delta` returns the bounding box of all dirty texels as a partial `ImageDelta` (or the whole image after growth) (`texture_atlas.rs:202-216`); `end_pass` hands it to the texture manager (`context.rs:3159-3166`).

**Where**: `epaint-0.37.0/src/text/{fonts.rs,galley_cache.rs,glyph_atlas.rs,font_face.rs,text_layout.rs}`, `epaint-0.37.0/src/texture_atlas.rs`, `epaint-0.37.0/src/text/mod.rs:43-81` (`TextOptions`).

**Cost per frame**: a hash of each `LayoutJob` per text widget per frame (cache hit) + copying its row meshes in the tessellator; full shaping + layout only for new/changed text; rasterization only for glyphs never seen at that size. Text that changes each frame (clock, counters) is re-laid out each frame.

**Strengths**: steady state text is almost free (cached galley with ready mesh); harfrust shaping and variable fonts; hinting; one atlas for all text = text batches well.

**Weaknesses / pitfalls on weak GPUs**
- Warm-up: (from a device application) ~13 ms per 1000 glyphs on x86, several times that on a Cortex-A9; the first frame of a screen with new sizes is the slow one (2.6-7.4 ms on x86 vs 0.1-0.5 ms steady). Hinting reconfigure on every size switch was ~1/3 of rasterization time; before upstream PR #8789 it reconfigured per glyph for variable fonts at the default instance (141.6 -> 36 ms warm-up). Fewer distinct sizes and static font instances help.
- `vello_cpu` context, resources and pixmap are allocated per glyph (`font_face.rs:155-160`).
- RGBA8 atlas as wide as `GL_MAX_TEXTURE_SIZE`: every height doubling re-uploads `width x height x 4` bytes with `glTexImage2D` and clones the whole image on the CPU (`texture_atlas.rs:209`). Guess: GC2000 reports 8192, so a 256-row atlas is 8 MiB on the CPU plus 8 MiB on the GPU.
- The 80% clear causes a re-rasterization storm of everything on screen in one frame.
- (from a device application) CJK fills the atlas fast; no CJK glyphs in Roboto -> ship a fallback.

**Knobs**: `Visuals::text_options` (`font_hinting`, `subpixel_binning`, `color_transfer_function`); `FontDefinitions` / `ctx.set_fonts` / `add_font`; `FontTweak::hinting`; `NativeOptions::system_font_fallback`; eframe features `default_fonts`, `system_fonts`; `TessellationOptions::round_text_to_pixels`; `ctx.fonts(|f| f.layout_no_wrap(..))` to measure. Warm-up API: none (from a device application: draw screens off-screen once).

#### zelazo

**What it does**
- Fonts: bundled fonts (`crates/zelazo-text/src/fonts.rs`, shared `Blob`s, `engine.rs:31-33`), app fonts via `add_font`, system fonts through fontique/fontconfig dlopen only in a window and by default only when a frame first has a missing glyph (`Harness::system_fonts_when_missing`, `crates/zelazo-shell/src/window.rs:356-365`; the render frame is redone after loading, `crates/zelazo-test/src/render.rs:205-208`).
- Shaping and line breaking: Parley 0.13 (`crates/zelazo-text/src/engine.rs`); whole-pixel advances option (`TextAdvances::Pixel`, `crates/zelazo-text/src/pixel.rs`).
- Caches (`crates/zelazo-text/src/cache.rs:17-105`): two-generation `TextCache` keyed by (style key, text) with borrowed-text lookups; a "turn" (drop the old generation) at `end_frame` after 8192 new entries (`cache.rs:9`), or at `CACHE_LIMIT = 65536` without frames (`engine.rs:29`). Separate caches: `shaped` (StyleKey, width), `widths`, `carets`, `placed` (StyleKey, box w/h bits, placement bits), `elided` (`engine.rs:89-97`). `StyleKey` = family, size bits, weight, line height, letter spacing, italic, advances (`engine.rs:43-70`; a named family clones its `String` per lookup).
- One engine behind a `Mutex` (`SharedText(Arc<Mutex<TextEngine>>)`, `crates/zelazo-text/src/measure.rs:11-20`), shared by the view (carets), layout (measure), the missing-glyph check and the GPU renderer on the render thread (`shape_placed` per changed text command, `crates/zelazo-gpu/src/scene/instances/mod.rs:299-300`).
- Glyph rasterization: skrifa outlines (hinting per `TextRaster::hinting`, hinting instances shared per face/size) -> vello_cpu path fill with anti-aliasing -> coverage curve applied (`crates/zelazo-gpu/src/scene/atlas.rs:85-123`); the same rasterizer as the CPU renderer so edges match.
- Subpixel positioning: `GLYPH_STEPS = (4, 1)`: quarter pixels across, whole pixels down (`crates/zelazo-text/src/outline.rs:78`); the glyph quad itself lands on whole pixels (`instances/mod.rs:166-171, 322-341`), so glyph quads qualify for the fast shader class.
- Atlas: one 2048x2048 single-channel texture (`ATLAS_SIDE`, `crates/zelazo-gpu/src/scene/mod.rs:22-23`; `LUMINANCE` on GLES2, `R8` on GLES3/GL, `crates/zelazo-gpu/src/gl/mod.rs:72-81`), 4 MiB, NEAREST sampling (`crates/zelazo-gpu/src/gl/scene.rs:201`). Shelf packer with 1 px padding (`atlas.rs:10-50`), `FxHashMap<GlyphKey, Option<Slot>>` (key: face id, face index, glyph id, size bits, step_x, step_y, raster). No growth and no per-glyph eviction: when full the atlas is cleared and the frame rebuilt once; on the second failure glyphs are dropped for that frame (`gl/scene.rs:248-286`, `atlas.rs:151-154`). Each new glyph is one `glTexSubImage2D` (`gl/scene.rs:84-101`).
- Missing glyph check every frame (`crates/zelazo-raster-cpu/src/glyphs.rs:34-103`): every text command not shared by `Arc` with the last list and whose hash is not in the "complete" set is shaped again and checked for `.notdef`; diagnostics `W-RENDER-004`.

**Where** `crates/zelazo-text/src/{engine,cache,measure,outline,pixel,shaped}.rs`, `crates/zelazo-gpu/src/scene/atlas.rs`, `crates/zelazo-raster-cpu/src/glyphs.rs`.

**Cost per frame** Unchanged text: nothing on the GPU side (quads kept). A text command whose `Arc` changed (moved row, recolor): `shape_placed` cache lookup under the global mutex, per glyph an atlas hash lookup, plus a `GlyphCheck` hash-set lookup/insert on the window thread. New glyph variants: outline + tiny-skia fill + one texture upload each.

**Strengths** Pixel-identical text between CPU and GPU; two-generation cache keeps steady-state frames allocation-free; borrowed lookups; lazy system fonts (first frame 483 -> 401 ms with the portal fix).

**Weaknesses / pitfalls** Global text mutex shared by window and render threads (contention possible while the render thread rebuilds many text quads); `placed` cache key includes box size, so a resize reshapes everything; atlas clear-all on overflow (a CJK-heavy screen can thrash); 4x horizontal variants multiply atlas entries; per-glyph upload calls; the missing-glyph check reshapes every moved text command in a scroll (its set is keyed by command hash, which includes the rect) and is pure diagnostics overhead in production.

**Knobs** `WindowOptions::bundled_fonts_only` / `ZELAZO_SYSTEM_FONTS=0`; `system_fonts_at_start` / `ZELAZO_SYSTEM_FONTS=1`; theme `text_hinting`, `text_coverage`, `text_advances` (`TextRaster`, `TextAdvances`); no knob for atlas size (512 tried in iteration 2: no RSS change because GPU memory is not counted in VmHWM).

### G5 Shapes to GPU geometry

**Comparison:** egui tessellates on the CPU every frame with 1 px feathering (cheap pixels, CPU work per shape). zelazo sends one quad per shape and computes coverage per pixel (little CPU, more GPU per pixel). On Vivante the fast class closes most of the gap; rounded and stroked shapes stay pixel-heavy in zelazo.

#### egui

**What it does**
- CPU tessellation of every shape into triangles, every frame, in `Context::tessellate` (`context.rs:3358-3398`). No SDF, no instancing, no GPU-side AA. The comment at `context.rs:3365-3367` says reusing last frame's tessellation was rejected because comparing shapes costs ~50% of tessellating them.
- Anti-aliasing = feathering: each edge gets an extra ring of vertices 1 physical pixel wide (`feathering_size_in_pixels: 1.0`, `tessellator.rs:739`, converted to points in `Tessellator::new`, `:1452-1457`) whose outer vertices have transparent color; the GPU interpolates the alpha. Filled path of n points: 2n vertices (inner at -0.5 px, outer at +0.5 px), 2n feather triangles + n-2 fill triangles (`tessellator.rs:879-937`). Thick stroke: 4 vertices per point (outer, middle, middle, fill), 6 triangles per segment; stroke + fill share the inner ring (`tessellator.rs:1185-1240`). Strokes thinner than the feathering become a faded 1 px line (`:1131-1150`, `:1365-1370`).
- Circles: unit-circle tables `CIRCLE_8/16/32/64/128` are compile-time constants; radius <= 2 -> 8 segments, <= 5 -> 16, < 18 -> 32, < 50 -> 64, else 128 (`tessellator.rs:36-172,345-377`). Small filled circles (radius <= ~8 px) become one textured quad sampling a pre-rasterized disc from the font atlas (`tessellator.rs:1656-1678`).
- Rects: no rounding -> 4 points (8 vertices, 10 triangles with feathering). Rounded: each corner is a quadrant of the same tables (3/5/9/17/33 points by radius) (`tessellator.rs:558-659`). Rects snap to the pixel grid (`round_rects_to_pixels`, `:2059-2093`); thin rects become line segments (`:2039-2056`); rotated rects supported (`:2179-2186`).
- Shadows: `Shadow::as_shape` -> one `RectShape` with `blur_width`; blur is implemented as a wider feathering ramp (linear falloff, not Gaussian), clamped to the rect size (`epaint-0.37.0/src/shadow.rs:48-67`, `tessellator.rs:2096-2111`).
- Gradients: no gradient brush; `Shape::gradient_rect` is a 4-vertex mesh with per-vertex colors (`shapes/shape.rs:323-347`). Textured fills via `RectShape::brush` (`tessellator.rs:2191-2216`).
- Images: `Shape::image` = a 4-vertex `Mesh` with the image's `TextureId`, no feathering (`shapes/shape.rs:396-400`).
- Beziers / ellipses / long paths (>32 points) are tessellated on the rayon pool if epaint's `rayon` feature is on (`tessellator.rs:2524-2575`).
- Culling: shapes whose bounds miss the clip rect are skipped (`coarse_tessellation_culling`, default `true`); text is culled per row (`tessellator.rs:2285`).

**Where**: `epaint-0.37.0/src/tessellator.rs` (options `:662-754`, `Tessellator` `:1420-1630`, rect `:1989-2224`, text `:2228-2375`, batching `:2480-2522`).

**Cost per frame**: CPU O(number of shapes x path points) for the whole screen, every frame; allocations for every output `Mesh`. (from a device application) 0.07-0.76 ms per frame on an i.MX8 A53; 3-7k vertices per real screen. GPU: vertex count is tiny; cost is fragments (G8).

**Strengths**: one tiny shader for everything; any shape works on GLES2; AA independent of MSAA; pixel snapping makes rect UIs crisp.

**Weaknesses / pitfalls**
- Nothing is cached between frames; a static screen is re-tessellated on every repaint.
- Feathering AA is approximate (1 px ramp), shadows are linear ramps; (from a device application) hand-built 1 px outlines from rects look jagged next to feathered shapes - use `Stroke`/`rect_stroke`.
- Every shape is blended (transparent feather ring), no opaque fast path.

**Knobs**: `ctx.options_mut(|o| o.tessellation_options = ..)`: `feathering`, `feathering_size_in_pixels`, `coarse_tessellation_culling`, `prerasterized_discs`, `round_text_to_pixels`, `round_line_segments_to_pixels`, `round_rects_to_pixels`, `bezier_tolerance`, `parallel_tessellation`, `validate_meshes`, `debug_paint_clip_rects`, `debug_paint_text_rects`, `debug_ignore_clip_rects` (`tessellator.rs:666-754`); `RectShape::round_to_pixels`; epaint feature `rayon`.

#### zelazo

**What it does**
- No tessellation for boxes: every command becomes one or more axis-aligned quads (`Instance`), the fragment shader computes analytic coverage (`crates/zelazo-gpu/src/scene/instances/mod.rs:220-392`).
- `Instance` = 5 x vec4 f32 = 80 bytes: `bounds` (pixels covered), `shape` (box of the distance field, or atlas corner), `clip` (l,t,r,b), `color` (premultiplied), `params` (radius / stroke width / blur sigma, kind, square-corner bits, packed extras) (`instances/mod.rs:27-41`). Kinds: FILL 0, STROKE 1, SHADOW 2, GLYPH 3, MEDIA 4, SEGMENT 5, TRIANGLE 6, GRADIENT 7 (`instances/mod.rs:12-19`).
- Fill/stroke: rounded-box SDF, coverage `clamp(0.5 - d)` (analytic AA, a 1 px ramp) on straight edges and the area under the arc in eight columns on a corner pixel, stroke = outer minus inner box (`crates/zelazo-gpu/src/gl/scene.frag:35-62, 225-241`); per-corner square bits.
- Shadow: one quad over the blurred extent, Gaussian approximated by 8 samples of an erf-based row integral (`scene.frag:64-97`); CPU uses an integer box blur (`crates/zelazo-raster-cpu/src/shadow.rs`).
- Gradient: one quad per pair of neighbouring stops, colours and angle packed into float params, unpremultiplied interpolation like vello_cpu (`instances/mod.rs:114-152`, `scene.frag:186-215`).
- Polyline: one capsule quad per segment (axis-aligned bounding quad of the capsule), coverage from the distance to the segment with egui-like feathering; a line thinner than 1 px is 1 px wide with its width as opacity; a segment adds at a joint only what lifts it to the larger coverage of it and the segment before, as the reference takes the larger (`crates/zelazo-gpu/src/scene/shapes.rs:1-12`, `scene.frag:140-169`, `crates/zelazo-scene/src/stroke.rs`).
- Polygon: ear clipping on the CPU once per command hash, cached in `PolygonCache` (dropped when unused for a frame), one quad per triangle with edge coverage only on outline edges (`shapes.rs:14-143`, `scene.frag:101-136`).
- Text: one quad per visible glyph (G4); decoration bars as FILL quads.
- CPU side computes only quads; all coverage math is per pixel on the GPU.

**Where** `crates/zelazo-gpu/src/scene/instances/mod.rs`, `scene/shapes.rs`, `gl/scene.frag`, `gl/fast.*`, `scene/shader.wgsl`.

**Cost per frame** CPU: O(changed commands) to build quads (kept quads reused, G10). GPU: every covered pixel of every quad runs the class's shader; capsules and shadows have large empty areas.

**Strengths** Few vertices, exact AA without MSAA, identical math to the CPU reference (verified with tolerance), no tessellation cache to manage for boxes.

**Weaknesses / pitfalls** Per-pixel SDF and erf-loop shadows are expensive on GC2000; diagonal polyline segments draw their whole bounding quad (overdraw); a spinner arc is many segment quads, each running the segment branch math; gradients use trig per pixel (`radians/cos/sin`). Many classes means many draw calls when they interleave (G8).

**Knobs** None at runtime beyond the theme (radius 0, no shadows, no gradients make quads fast); `Polyline::spinning` avoids rebuilding but not the per-pixel cost.

### G6 Clipping

**Comparison:** egui scissors per mesh, so each clip change costs a new draw call and buffer upload. zelazo clips in the fragment shader or in the vertex stage for fast quads, with no draw-call cost. zelazo wins on draw calls, egui wins on per-pixel work for the non-fast classes.

#### egui

**What it does**
- Every painted shape is stored as `ClippedShape { clip_rect, shape }` with the clip rect of the `Painter`/`Ui` that painted it (`egui-0.37.0/src/painter.rs:213-220`, `epaint-0.37.0/src/lib.rs:128`).
- CPU: shapes fully outside their clip are culled (G5). No geometric clipping of partially visible shapes.
- GPU: one `glScissor` per `ClippedPrimitive`, clip rect converted to physical pixels, rounded to integers, clamped, y flipped (`egui_glow-0.37.0/src/painter.rs:764-796`); scissor test enabled for the whole paint (`painter.rs:306`). No stencil, no masks, no rounded clipping.
- Batching rule: a new mesh (= draw call) starts whenever the clip rect differs from the previous shape's, even if nothing is cut (`tessellator.rs:1518-1535`).

**Where**: `epaint-0.37.0/src/tessellator.rs:1476-1560`, `egui_glow-0.37.0/src/painter.rs:411-421,764-796`.

**Cost per frame**: scissor itself is free on the GPU; the cost is the extra draw calls (G8).

**Strengths**: simple and exact for rectangles; text rows and shapes outside are not even tessellated.

**Weaknesses / pitfalls on weak GPUs**: (from a device application) every `with_clip_rect`, `ScrollArea`, and child `Ui` with its own clip splits the batch: 50-160 draw calls per screen for only 3-7k vertices. Upstream PR #8793 (keep a shape in the current mesh when both clip rects let through the same pixels) measured 149 -> 7, 128 -> 20, 117 -> 28 draw calls. On stock 0.37: do not clip what fits (measure the galley, clip/elide only when wider than the cell).

**Knobs**: `Painter::with_clip_rect`, `Ui::set_clip_rect`/`shrink_clip_rect`; `TessellationOptions::debug_paint_clip_rects` to see them; `debug_ignore_clip_rects`.

#### zelazo

**What it does**
- Layout computes for each node the intersection of all ancestor clips (`Command::clip`, `crates/zelazo-scene/src/op.rs:349-358`); a node with a border clips its children inside the border.
- GPU, plain classes: per-fragment clip with a 1 px soft edge, `edges = clamp(point+0.5-clip.xy)*clamp(clip.zw-point+0.5)` (`crates/zelazo-gpu/src/gl/scene.frag:243-245`); the quad itself is not shrunk.
- GPU, fast class: the clip is applied per vertex by clamping the quad corners to the clip (`crates/zelazo-gpu/src/gl/fast.vert:22`), so clipped pixels are never shaded; only allowed when the clip is on whole pixels or contains the whole quad (`crates/zelazo-gpu/src/gl/kinds.rs:77-92`).
- Glyphs are also cut to their text command bounds (`instances/mod.rs:301-302`) and glyph quads fully outside the visible area are dropped at build time (`instances/mod.rs:342-345`); commands whose bounds miss the window are skipped (`instances/mod.rs:229-234`).
- Scissor is used only for damage regions (G9), not for clips. No stencil.
- CPU renderer: clip masks; whole-pixel clips are written by `memset` rows (`crates/zelazo-raster-cpu/src/clip.rs`), clip changes counted in `RenderStats::clip_changes`.

**Where** `gl/fast.vert`, `gl/scene.frag`, `gl/kinds.rs`, `scene/instances/mod.rs`, `crates/zelazo-raster-cpu/src/clip.rs`, `crates/zelazo-raster-cpu/src/bounds.rs`.

**Cost per frame** Free for fast quads (vertex clamp); for plain classes 2 extra clamps and a `vec4` varying per fragment, and clipped-away pixels of a quad are still rasterized and shaded.

**Strengths** No state changes or draw-call breaks for clips (unlike scissor-per-clip renderers such as egui); correct fractional clips.

**Weaknesses / pitfalls** A plain quad partly outside its clip (rounded row half scrolled out) shades its whole area; the scene builder does not cull nodes outside their clip, so a 400-row list builds commands for all rows every time they move (G11); fractional clips demote glyphs to the plain class.

**Knobs** None.

### G7 Images and textures

**Comparison:** egui: RGBA8 textures, every full update reallocates with glTexImage2D, mipmaps regenerated. zelazo: named lazy assets, one texture per source and size, GPU YUV for video, but textures dropped after one undrawn frame and every image is its own draw call. zelazo wins for video, egui is simpler for many small icons (atlas-free but still per-texture draws).

#### egui

**What it does**
- In: the app (or `egui_extras` loaders through `egui::load`) produces a `ColorImage` (`Vec<Color32>`, premultiplied sRGB RGBA8) and calls `ctx.load_texture(name, image, options)` -> `TextureManager::alloc` returns `TextureId::Managed(n)` + `TextureHandle` (refcounted) and queues `ImageDelta::full` (`egui-0.37.0/src/context.rs:2814-2850`, `epaint-0.37.0/src/textures.rs:34-50`). Decoding is not egui's job (the image loader in egui_extras decodes; SVG is rasterized by `resvg` with a size hint, `egui-0.37.0/src/load/texture_loader.rs:49-83`).
- Updates: `TextureHandle::set(image, options)` queues a FULL delta; `set_partial(pos, image, options)` a partial one (`epaint-0.37.0/src/texture_handle.rs:70-90`). Dropping the last handle queues a free (`texture_handle.rs:26-28`, `textures.rs:72-80`).
- Upload (`egui_glow-0.37.0/src/painter.rs:510-636`): `glCreateTexture` on first use; for every delta 4x `glTexParameteri` (filters, wrap), `UNPACK_ALIGNMENT 1`; partial (`pos: Some`) -> `glTexSubImage2D`; full (`pos: None`) -> `glTexImage2D` even when the size did not change (reallocates storage in many drivers); `glGenerateMipmap` after every upload if `mipmap_mode` is set. Internal format `RGBA8` (`RGBA` on ES 1.00), never sRGB (`srgb_textures = false`, `painter.rs:175,584-595`). Deltas are applied before drawing, frees after (`painter.rs:356-378`).
- Sampling: `TextureOptions` (default `LINEAR`, clamp, no mipmaps) -> GL filters (`painter.rs:24-53`, `epaint-0.37.0/src/textures.rs:160-212`). The font atlas uses `LINEAR` (`texture_atlas.rs:190-193`).
- Native GL textures: `Painter::register_native_texture` / `replace_native_texture` (`painter.rs:649-661`).
- Each texture is its own GL texture; there is no shared atlas for user images.

**Where**: `epaint-0.37.0/src/textures.rs`, `texture_handle.rs`, `image.rs:474-490`; `egui_glow-0.37.0/src/painter.rs:510-661`.

**Cost per frame**: zero for unchanged textures; for a changed one: CPU copy into `ColorImage` + `glTexImage2D`/`glTexSubImage2D` of the full RGBA8 data (4 B/px).

**Strengths**: simple model, explicit deltas, partial updates exist for the atlas and `set_partial`.

**Weaknesses / pitfalls on weak GPUs**
- Video: full `glTexImage2D` per frame (upstream PR #8795 switches to `glTexSubImage2D` when the size is unchanged: Intel UHD painting thread -55% for 1280x960 per frame; llvmpipe no change).
- RGBA8 only; no YUV / external textures path; conversion to premultiplied `Color32` is on the CPU.
- Each icon texture/size is its own draw-call break: text -> icon -> text = 3 draw calls (from a device application).
- (from a device application) never `load_texture` per frame; one `TextureHandle` per stream + `set()`; decode JPEG straight into `Vec<Color32>` on a worker thread (opaque JPEG RGBA == premultiplied, -6 points CPU of the camera thread); zune-jpeg on armv7 needs `-C target-feature=+neon`; SVG icons rasterized with resvg at exact pixel size as a white mask, tinted at paint time, cached in `ctx.data` by (name, w, h).
- Images drawn much smaller than their texture alias with plain `LINEAR`; `mipmap_mode: Some(Linear)` costs `glGenerateMipmap` on every upload.

**Knobs**: `TextureOptions` (`LINEAR`, `NEAREST`, wrap modes, `mipmap_mode`); `TextureHandle::set` / `set_partial`; `Options::reduce_texture_memory`; `Painter::register_native_texture` for GL-side images.

#### zelazo

**What it does**
- Sources: `Op::Image { source, tint }`, `Op::Video`, `Op::Canvas` reference names; pixels come from `Assets` (`crates/zelazo-raster-cpu/src/assets.rs:43-60`).
- `SharedAssets` (`assets.rs:112-265`): `Arc<RwLock<HashMap<name, Stored>>>`; `replace(name, Rgba8Image)` returns a versioned source (`name`, `name#2`, ...) so views redraw; `replace_png(name, bytes)` stores the PNG undecoded with its IHDR size and decodes on first `image()` through a `OnceLock` (`assets.rs:189-200, 143-150`; the decoded image is then kept forever).
- `SvgAssets` (`crates/zelazo-svg/src/lib.rs:291-405`): source strings like `gear@24x24#colors`; each requested size is rendered once by resvg into an RGBA mask (white, tinted by `foreground`) and cached in a `Mutex<HashMap<source, Option<Arc<Rgba8Image>>>>` without eviction (`lib.rs:365-383`). `add_lazily(name, &'static [u8])` parses the file only on first draw/measure (`lib.rs:337-340`; spinner first frame 405 -> 393 ms).
- Per frame the window thread snapshots the pixels the list references (`Media::of`, `crates/zelazo-shell/src/frame.rs:30-56`) so the render thread draws a consistent frame.
- GL upload (`crates/zelazo-gpu/src/gl/media.rs:72-143`): one texture per (kind, source), RGBA8, LINEAR filtering; reupload when the `Arc` of the pixels changed (`scene/pixels.rs:25-31`); straight alpha premultiplied on upload by a full scan (`pixels.rs:55-67`, opaque images borrowed as-is); textures of sources not drawn in the previous frame are deleted at `begin_frame` (`media.rs:58-69`). Media quads are `volatile` and rebuilt every frame (`instances/mod.rs:363-388`).
- Video: `Videos` hub; RGBA frames uploaded directly; NV12/I420 uploaded as R8/RG8 (LUMINANCE/LUMINANCE_ALPHA on GLES2) planes and converted to RGBA by a small GPU pass (`crates/zelazo-gpu/src/gl/yuv.rs`, `gl/yuv.frag`), on the CPU where the driver cannot draw into the texture (`media.rs:123-131`). A new frame damages only its command's rect without a view rebuild (`Harness::take_video_frames`, `crates/zelazo-shell/src/session.rs:401-418`).
- CPU renderer: opaque images on whole pixels copied row by row, scaled ones resampled once and kept (`ScaledImages`, `crates/zelazo-raster-cpu/src/media.rs`).

**Where** `crates/zelazo-raster-cpu/src/assets.rs`, `crates/zelazo-svg/src/lib.rs`, `crates/zelazo-shell/src/frame.rs`, `crates/zelazo-gpu/src/gl/media.rs`, `scene/pixels.rs`, `gl/yuv.rs`, `scene/media.rs` (wgpu).

**Cost per frame** O(media commands) lookups twice per frame (window-thread snapshot with `RwLock`/`Mutex` + `HashMap` + string parsing; render-thread linear scan of `entries` by source string, `media.rs:77-80`), plus a full-texture upload when the `Arc` changed.

**Strengths** Lazy PNG decode and lazy SVG parse cut startup; versioned sources make image replacement explicit; YUV converted on the GPU; snapshot avoids tearing between threads.

**Weaknesses / pitfalls** One texture per image and per SVG size: every distinct icon breaks the batch (one draw call + texture bind per icon run); a texture of an image scrolled off screen for one frame is deleted and re-uploaded when it comes back (scrolling lists with icons); whole-texture reupload for any change (no sub-rect updates for video); premultiply scan per upload; decoded PNGs and SVG rasters never freed.

**Knobs** `SharedAssets::replace_png`, `SvgAssets::add_lazily`, `Element::image` and `Element::video` with `MediaFit`; no knob for filtering, atlas packing or texture eviction policy.

### G8 GPU submission

**Comparison:** egui: one branch-free shader, 20-byte vertices, two glBufferData per draw call. zelazo: seven programs by quad class, 96-byte instances expanded to 4 indexed vertices (416 B per quad) on GLES2, uploads only changed ranges. egui wins on bytes per shape and program switches; zelazo wins on uploads when little changes.

#### egui

**What it does**
- One program, compiled once in `Painter::new` (`egui_glow-0.37.0/src/painter.rs:184-214`). GLSL version from `GL_SHADING_LANGUAGE_VERSION`: GL 1.20/1.40 or ES 1.00 (`#version 100`, attribute/varying, used on GLES2) / ES 3.00 (`shader_version.rs:22-71`). `#define NEW_SHADER_INTERFACE` and `#define DITHERING 0|1` are prepended; dithering is a preprocessor `#if`, not a runtime branch.
- Vertex shader (`egui_glow-0.37.0/src/shader/vertex.glsl`): `gl_Position = (2*pos.x/screen.x - 1, 1 - 2*pos.y/screen.y)` in points; outputs `v_rgba_in_gamma = a_srgba / 255.0` (vec4) and `v_tc` (vec2). Uniforms: `u_screen_size`, `u_sampler`.
- Fragment shader (`shader/fragment.glsl`): `precision highp float` if `GL_FRAGMENT_PRECISION_HIGH`, else `mediump` - so on GLES2 with highp support both varyings (6 floats) are highp. Computes `texture2D(u_sampler, v_tc) * v_rgba_in_gamma` (multiplication in gamma space, "the only way to get text to look right"), then if `DITHERING`: interleaved gradient noise from `gl_FragCoord.xy` (2 MAD, 2 `fract`), scaled by 0.95/255, added to rgb. No branches. A texture fetch happens for every fragment, also for untextured shapes (they sample the white texel at UV (0,0) of the font atlas, `epaint-0.37.0/src/lib.rs:99`).
- Vertex format: `epaint::Vertex` `#[repr(C)] { pos: Pos2 (2x f32), uv: Pos2 (2x f32), color: Color32 (4x u8) }` = 20 bytes (`epaint-0.37.0/src/mesh.rs:4-24`). Attributes: `a_pos` 2x FLOAT, `a_tc` 2x FLOAT, `a_srgba` 4x UNSIGNED_BYTE not normalized (divided in the shader) (`painter.rs:222-248`). Indices `u32`, drawn as `GL_UNSIGNED_INT` (`mesh.rs:66`, `painter.rs:494-499`); on GLES2 this needs `OES_element_index_uint` (a device application runs, so Vivante has it). `Mesh::split_to_u16` exists but egui_glow does not use it.
- VAO if available (core, or `OES_vertex_array_object` on ES), else attributes re-specified on bind (`egui_glow-0.37.0/src/vao.rs:31-160`).
- Per frame: `prepare_painting` once (scissor on, cull off, depth off, blend on, viewport, program, uniforms, VAO) (`painter.rs:300-349`). Per `ClippedPrimitive::Mesh`: `glScissor`, `glBindBuffer(ARRAY) + glBufferData(STREAM_DRAW, whole mesh vertices)`, `glBindBuffer(ELEMENT) + glBufferData(STREAM_DRAW, indices)`, `glBindTexture`, `glDrawElements(TRIANGLES)` (`painter.rs:411-506`). Buffers are re-specified (orphaned) every draw of every frame; one VBO + one IBO object shared by all draws. No redundant-state filtering.
- Batching: consecutive shapes go into the same mesh while clip rect AND texture id are equal; any change starts a new mesh = one more draw call; paint order is preserved, no reordering (`epaint-0.37.0/src/tessellator.rs:1518-1535`). `Shape::Callback` always becomes its own primitive (`:1509-1516`).
- `Shape::Callback` (`egui_glow::CallbackFn`): eframe sets `glViewport` to the callback rect, calls the user closure with `&Painter` (raw `glow::Context`), then re-runs `prepare_painting` to restore state (`painter.rs:422-455`). Renders into the default framebuffer (`intermediate_fbo()` is always `None`, `painter.rs:293-298`).
- Blending: always on, premultiplied: `FUNC_ADD`, color `ONE, ONE_MINUS_SRC_ALPHA`, alpha `ONE_MINUS_DST_ALPHA, ONE` (`painter.rs:313-324`). No depth, no opaque pass.
- sRGB/gamma: everything in gamma space. Textures are non-sRGB `RGBA8`, vertex colors are sRGB bytes, `GL_FRAMEBUFFER_SRGB` is explicitly disabled when `ARB_framebuffer_sRGB` exists, blending is in gamma space (`painter.rs:175-182,326-329`). Clear color is also gamma (`eframe-0.37.0/src/epi.rs:245-256`).
- Debug builds call `glGetError` after every GL step (`egui_glow-0.37.0/src/lib.rs:38-50`), a pipeline sync per draw.

**Where**: `egui_glow-0.37.0/src/painter.rs`, `shader/*.glsl`, `shader_version.rs`, `vao.rs`; `epaint-0.37.0/src/mesh.rs`.

**Cost per frame**: GPU: full-screen clear + every shape's pixels blended + texture fetch + (default) dither math on every fragment of every draw; overdraw of panel backgrounds. CPU/driver: per draw ~6 GL calls including 2 buffer re-specifications; vertex upload O(vertices) every frame.

**Strengths**: one tiny, branch-free shader that runs on GL 2.0 / GLES2 / WebGL1; no shader permutations to compile; trivial state.

**Weaknesses / pitfalls on weak GPUs (Vivante GC2000, GLES2)**
- (from a device application) ~90% of the UI thread is the GL driver on the i.MX6; draw-call count and buffer uploads decide the cost, not egui. 50-160 draws per screen on stock 0.37. Upstream PR #8794 (one VBO + IBO per frame, draw at offsets): painting thread -58% on Intel UHD at 150 meshes, llvmpipe -11%.
- Dithering on by default (`NativeOptions::dithering = true`, `eframe-0.37.0/src/epi.rs:500`): extra ALU on every fragment; 6-9% of raster time on llvmpipe; on a fill-bound Vivante pure cost on flat palettes (from a device application: off, 149/149 screens identical at an 8/255 threshold).
- highp varyings (vec4 + vec2) whenever the driver reports highp in fragments; on this GPU several highp varyings alone cost about a third of the frame rate (device context); egui gives no way to request mediump except `shader_prefix`, which eframe always passes as `""` (`glow_integration.rs:297-302`). Guess: a custom build with mediump would be faster.
- Every pixel is blended and textured; no early-out for opaque fills.

**Knobs**: `NativeOptions::dithering` (the application sets `false`, the port's shell crate); `glow_options.shader_version` (force ES 1.00 / 3.00); `glow_options.hardware_acceleration`; `NativeOptions::multisampling`, `depth_buffer`, `stencil_buffer` (config only, egui does not use them); `TessellationOptions::feathering`; `egui_glow::Painter::new(gl, shader_prefix, ..)` when not using eframe.

#### zelazo

**What it does**
- glow renderer (`crates/zelazo-gpu/src/gl/scene.rs`): one dynamic VBO (`capacity` doubles to the next power of two, min 1024 quads, `scene.rs:320-326`, `scene/mod.rs:24`). GLES3/GL: instanced, 96 bytes per quad, `glDrawArraysInstanced(TRIANGLES, 0, 6, n)` with 5 divisor-1 attributes re-pointed per draw call because ES 3.0 has no base instance (`scene.rs:469-478`). GLES2: each quad expanded on the CPU to 4 vertices of `corner(8 B) + Instance(96 B)` = 104 B, 416 B per quad (`gl/vertices.rs`), `glDrawElements(TRIANGLES, UNSIGNED_SHORT)` through a static index buffer of 16384 quads (the attributes move per piece past it) or the merged order.
- Upload: only changed ranges from `KeptQuads` (`scene.rs:139-154, 315-353`); more than `MAX_UPLOADS = 64` ranges become one span (`scene/mod.rs:26`); a background quad sits after the frame's quads for region repaints.
- Batching: `batches` cut the paint-ordered quads where the media texture changes (`crates/zelazo-gpu/src/scene/batch.rs:13-33`); `runs` cut them further where the shader class changes (`crates/zelazo-gpu/src/gl/kinds.rs:114-135`). One draw call per run, in paint order, no reordering. `SceneFrameStats::draw_calls` = runs (`gl/scene.rs:293`).
- Shader classes (`gl/kinds.rs:25-92`): `Fast` (fill without radius whose quad is the box on whole pixels, or glyph, under a whole-pixel or containing clip) uses `fast.vert/frag`: vertex-side clip clamp, 2 varyings (`vec4 v_color`, `vec3 v_texel`), fragment = `color * mix(texture(atlas).r, 1.0, v_texel.z)` (one texture fetch even for boxes) (`gl/fast.vert:1-28`, `gl/fast.frag:1-10`). `Plain` (fills/strokes with SDF, glyphs not fast), `Shadow`, `Media`, `Segment`, `Triangle`, `Gradient` share `scene.vert` (5 vec4 varyings) and `scene.frag` compiled with one `#define CLASS_*` so each program contains only its branch (`kinds.rs:169-187`). Plain still branches glyph vs box vs stroke at run time (`scene.frag:225-241`).
- Precision: `precision highp float` in every shader on GLES2/GLES3 (`crates/zelazo-gpu/src/gl/program.rs:16-38`); GLES2 is refused if fragment highp has < 23 bits or max texture < 2048 (`gl/scene.rs:158-178`). Fast and Plain are built at start, the rest on first use (`kinds.rs:149-167`).
- State per frame: `plain_state` disables depth, stencil, cull, dither, scissor, blend, sRGB (`gl/mod.rs:204-225`); blending premultiplied `ONE, ONE_MINUS_SRC_ALPHA` (`gl/scene.rs:419-439`); per run: `use_program` + `uniform4f(u_target)` + `bind_texture` (+ 5 attrib pointers on GLES3) (`kinds.rs:189-200`, `scene.rs:454-479`).
- Colour: no sRGB conversion anywhere, colours are display-encoded (`gl/mod.rs:219-222`); `GL_DITHER` disabled; no dithering in shaders.
- wgpu renderer (`crates/zelazo-gpu/src/scene/renderer.rs`, `scene/shader.wgsl`): one uber-shader with all kinds, flat varyings, one draw call per texture change; same `Instance`, same kept quads.

**Where** `crates/zelazo-gpu/src/gl/{scene.rs,kinds.rs,program.rs,mod.rs,*.vert,*.frag}`, `scene/{batch,instances}`.

**Cost per frame** CPU: `runs()` classifies every quad every frame (O(quads), `scene.rs:287`), GLES2 expansion of changed ranges x6, `bufferSubData` per range. GPU: draw calls = runs x damage regions (G9); per pixel: fast class ~1 texture fetch + 1 mul; plain class SDF + clip + 5 highp varyings.

**Strengths** Program per class keeps the expensive branches off fast quads ("the same list scrolls at 30" instead of 5 fps, `kinds.rs:1-6`); vertex-side clip for fast quads; partial VBO uploads; program binary cache (G13).

**Weaknesses / pitfalls (GC2000)** 5 highp `vec4` varyings in all non-fast classes (the outline notes several highp varyings alone cost ~1/3 of frame rate); fast boxes still sample the atlas; class switches in paint order explode draw calls (a row of rounded background + text + border = Plain, Fast, Plain: 3 runs, each with `use_program` and uniform upload); 6x vertex duplication and 528 B per quad on GLES2 (~7x egui's 20 B vertices, (guess) for a typical glyph-heavy frame several times the bytes egui sends); `u_target` uniform re-sent on every run; no instancing or index buffer on GLES2.

**Knobs** `ZELAZO_GL_API=gles3|gl|gles2` (level), `Renderer::Glow|Gpu`, cargo features `glow`/`wgpu`. No knob for precision, class merging or batching strategy.

### G9 Presenting

**Comparison:** egui: no damage at all, full clear, redraw and swap every frame. zelazo: damage-scissored redraw into an FBO, damaged copy and swap with damage. zelazo wins clearly for small changes (spinner, clock, cursor), but pays an extra FBO-to-window pass on every frame.

#### egui

**What it does**
- Full `glClear(COLOR_BUFFER_BIT)` of the whole surface with scissor disabled every frame (`egui_glow-0.37.0/src/painter.rs:733-752`), done before `App::ui` when there is one viewport so apps can paint under egui (`glow_integration.rs:768-806`), after it otherwise (`:878-880`).
- Full redraw of all primitives, then `window.pre_present_notify()` + `gl_surface.swap_buffers()` (plain `eglSwapBuffers`, no damage) (`glow_integration.rs:939-949`).
- Partial redraw: none. There is no damage tracking, no buffer age query, no `eglSwapBuffersWithDamageKHR` / `EGL_KHR_partial_update` anywhere in eframe, egui_glow or egui-winit (grep for `damage` / `buffer_age` finds nothing). Whatever changed, the whole window is cleared, redrawn and presented.
- EGL/GLX choice: `glutin_winit::ApiPreference::FallbackEgl` (GLX first on X11, EGL on Wayland) (`glow_integration.rs:1228-1232`); context attempts: default, then GLES, then compatibility profile (`glow_integration.rs:1859-1885`).

**Where**: `eframe-0.37.0/src/native/glow_integration.rs:757-950,1166-1340`.

**Cost per frame**: proportional to window pixels (1024x1280 = 1.3 M blended fragments + overdraw) regardless of what changed; plus the compositor's work for a full-surface damage.

**Strengths**: simple, no stale-pixel bugs, works with any buffer count.

**Weaknesses / pitfalls on weak GPUs**
- A 20x20 spinner costs a full 1024x1280 frame. Weston with the g2d renderer copies wl_shm buffers whole (device context).
- (from a device application) prototype / upstream PR #8791: shape diff vs previous frame -> `Damage::None | Partial(<= 4 rects) | Full`, union over buffer age, scissored clear, tessellate only shapes touching it, `eglSwapBuffersWithDamageKHR`. i.MX8 with a 30 fps camera preview: app CPU 42% -> 34%, 1150 of ~1177 frames partial, pixel-identical outside the preview; Intel UHD 100 buttons + spinner GPU busy 27.6% -> 20.4%; diff ~19 us/frame x86, ~0.4 ms on A53 for 111 shapes. Vivante on the i.MX6 advertises `EGL_EXT_buffer_age`, `EGL_KHR_swap_buffers_with_damage`, `EGL_KHR_partial_update` on Wayland; i.MX8 reports buffer age 3. `GPU_VIV_EXT_RESOLVE=0` is needed for swap damage to be honoured (device context). `EFRAME_PREFER_EGL=1` exists only in that patch, not in stock 0.37.

**Knobs**: `App::clear_color`; `NativeOptions::viewport.transparent`; `glow_options.vsync` (X11 only). Partial redraw: none in stock (patch needed).

#### zelazo

**What it does**
- glow path (`crates/zelazo-shell/src/glow.rs:113-212`): the display list is drawn into a persistent frame texture `canvas` (an FBO, `crates/zelazo-gpu/src/gl/frame.rs:69-174`). If the frame is new or damage is unknown: clear + all runs; else the regions, merged down to `MAX_SCISSORED_REGIONS = 16` by the pixels a union adds (`zelazo_gpu::merged_regions`): for each region scissor, the background (a quad, or a scissored clear when it is translucent; wgpu draws the quad without blending), then every run (`gl/scene.rs:375-400`). Damage regions are grown by 1 px (`crates/zelazo-gpu/src/rects.rs:33-44`).
- Then the canvas is copied to the window back buffer with a full-screen textured quad (`frame.frag`, NEAREST), scissored to the regions the back buffer is missing: `stale_regions(buffer_age, damage, last_damage)` = this frame's damage for age 1, union with the previous frame's for age 2, whole frame otherwise (`crates/zelazo-shell/src/soft.rs:180-194`, `glow.rs:184-191`, `gl/frame.rs:249-279`).
- Swap: `eglSwapBuffersWithDamage` with the damage when the partial copy was possible, plain swap otherwise (`crates/zelazo-gpu/src/gl/context.rs:255-276`); surface created double-buffered (`context.rs:155-158`, Vivante's single buffer is left unattached).
- Debug overlay forces whole-frame copies for two frames (`glow.rs:187, 197-199`).
- CPU path (`soft.rs:58-159`): the window thread copies damaged rows of the harness frame into a spare buffer (`frame.rs:151-171`), the render thread converts damaged RGBA rows to XRGB into the softbuffer buffer and `present_with_damage` (same buffer-age rule).
- `CpuGl` (`Renderer::CpuGl`): CPU frame regions uploaded with `glTexSubImage2D` into the canvas texture, then the same copy and damaged swap (`gl/frame.rs:191-245`, `glow.rs:168-173`).
- wgpu: frame texture copied (`copy_to`) or drawn to the surface texture, full present, no damage (`wgpu_painter.rs:203-228`).

**Where** `crates/zelazo-shell/src/{glow.rs,soft.rs,frame.rs,painter.rs,wgpu_painter.rs}`, `crates/zelazo-gpu/src/gl/{frame.rs,context.rs}`.

**Cost per frame** Little changed: scene pass limited to the damage by scissor (but every run is still submitted per region, all vertices transformed per region), plus a copy of the damage (age 1) to the window. Unknown age or overlay: full-screen copy of 1024x1280 RGBA every frame on top of the scene pass.

**Strengths** Damage tracked from the display-list diff, honoured end to end (scene pass, copy, compositor); the persistent canvas makes repaint of a region exact without redrawing the rest; CPU path writes only damaged pixels (llvmpipe avoided).

**Weaknesses / pitfalls** Always two passes (scene into FBO, then FBO to window): an extra texture read+write of the damaged area every frame that egui (drawing straight to the back buffer) does not pay; with 16 scissored regions the whole run list is replayed 16 times; damage beyond 16 regions repaints the full canvas; the 1 px growth defeats some region merges; on i.MX6 `GPU_VIV_EXT_RESOLVE=0` is needed or the buffer age/damage is not honoured; with weston g2d and wl_shm (CPU path) the compositor copies the whole buffer anyway (spinner cpu 20 fps, weston 68% CPU; cpu-gl 30 fps).

**Knobs** `ZELAZO_PARTIAL_PRESENT=0` (whole-frame copy and plain swap, `glow.rs:88`); `Renderer::Cpu` / `CpuGl` / `ZELAZO_RENDERER=cpu|cpu-gl`; `MAX_SCISSORED_REGIONS` and `MAX_REGIONS = 32` (diff, `crates/zelazo-scene/src/diff.rs:11-12`) and `MAX_UNSHOWN_REGIONS = 64` (`crates/zelazo-test/src/harness.rs:36-37`) are constants, not options.

### G10 Incrementality

**Comparison:** egui reuses only galleys, glyphs and textures; everything else is recomputed. zelazo memoizes every stage and checks reuse against a from-scratch reference in tests; the weak spot is that a moved command counts as new (its rect is in the hash).

#### egui

**What it does** (what survives from the previous frame, per stage)
- UI: nothing; all app/widget code reruns. Kept: `Memory` (ids, focus, areas, `data`), previous widget rects for hit-testing.
- Layout: nothing recomputed incrementally; only remembered container sizes / grid widths.
- Text: galley cache (laid-out text + row meshes) for every `LayoutJob` used in the previous pass; glyph bitmaps in the atlas until the 80% reset.
- Geometry: nothing. Shapes are rebuilt and fully re-tessellated every frame (`context.rs:3365-3367` explains why). Only static tables (unit circles) and the pre-rasterized discs are reused.
- GPU buffers: nothing; all vertices and indices are re-uploaded with `glBufferData` every frame, per draw.
- Textures: kept; only deltas uploaded (font atlas: dirty bounding box; user textures: what the app `set`s).
- Pixels: nothing; full clear + full redraw + full swap (G9).

**Where**: see G2, G4, G5, G8, G9.

**Cost per frame**: ~constant for a given screen: O(widgets + shapes + vertices + window pixels), independent of the size of the change.

**Strengths**: no invalidation bugs, no cache coherency logic; steady-state CPU is small on desktop (from a device application: pass + tessellation 0.1-0.5 ms on x86).

**Weaknesses / pitfalls on weak GPUs**: the work that is not incremental (driver uploads, draw calls, full-window fill) is exactly what dominates on Vivante; repaint frequency control (G1) is the only lever without patches.

**Knobs**: repaint control (G1); `FrameCache` / `ctx.data` for app-side memoization; `ui.is_rect_visible` to skip work.

#### zelazo

**What it does, stage by stage**
- View: not rebuilt without a message or a read value changing (G2); `memo` subtrees moved, not rebuilt; scroll without rebuild unless `ViewCx::scroll(key)` was read (`crates/zelazo-test/src/input.rs:431-442`).
- Tree changes: `TreeChanges::{None, Nodes(marks), Spliced, All}` (`crates/zelazo-ir/src/changes.rs:6-54`); without marks every node's `Node::digest` (64-bit hash of all own fields, `crates/zelazo-ir/src/digest.rs:378`) is compared with the last frame's (`crates/zelazo-layout/src/changes.rs:36-73`).
- Layout: kept taffy tree, answers per leaf, only touched nodes placed (G3); `Frame::placed` lists nodes whose place may differ.
- Scene: `SceneMemory::build_from` (`crates/zelazo-scene/src/memory.rs:108-208`) looks only at marked nodes, `placed` nodes, noisy nodes and subtrees under a node whose inherited text style / fade / owner changed (`crates/zelazo-scene/src/memory/look.rs:45-184`); a repainted node whose new command has the same hash keeps the old `Arc<Command>` (`look.rs:256-275`); interaction (hover/pressed/focus) changes repaint only the affected nodes and their `part` children (`memory.rs:183-198`). `build_scene_with` from scratch is the reference, checked in tests (`E-APP-005`, `crates/zelazo-test/src/render.rs:165-182`).
- Diff: `diff(previous, next)` (`crates/zelazo-scene/src/diff.rs:46-91`) skips the common prefix and suffix by `Arc::ptr_eq` or (key, part), compares hashes there, matches only the middle run by key; damage = union of old and new `Command::bounds` coalesced (`diff.rs:149-170`), reordering -> full damage.
- Animator and spin modify only affected commands (`crates/zelazo-scene/src/animate.rs:156-245`, `crates/zelazo-scene/src/spin.rs:10-27`).
- GPU quads: `KeptQuads::update` (`crates/zelazo-gpu/src/scene/instances/kept.rs:48-118`) keeps the quads of a command whose `Arc` is the same at the same index and not volatile; a changed command with the same quad count is overwritten in place (and only uploaded if its bytes differ); a different count truncates and rebuilds everything after it.
- GPU buffers: only changed ranges uploaded (G8). Glyphs: atlas persistent. Textures: kept while drawn every frame.
- Pixels: the canvas texture keeps the previous frame; only damage is redrawn and copied (G9). CPU path: `CpuRenderer::repaint` of regions on the kept frame (`crates/zelazo-test/src/render.rs:349-377`).

**Cost per frame (fixed O(commands) parts that run even for a 1-node change)**: `with_scroll_bars` copies the whole `Vec<Arc<Command>>` (atomic increments, `memory.rs:290-311`); `DisplayList::scaled` recreates every command when scale != 1 (`crates/zelazo-scene/src/scale.rs:150-170`, called at `render.rs:190-192`); `turn_lines` scans all commands (`spin.rs:12-25`); the animator does a `HashMap<NodeKey>` lookup per command whenever any motion exists and builds a new `seen` map per frame (`animate.rs:162-212`); `kept_commands` zip count (`render.rs:217-220`); `GlyphCheck` and `AssetCheck` scans (`render.rs:205-216`); `Media::of` over all commands (`frame.rs:39-54`); `KeptQuads::update` walks all commands; `runs()` classifies all quads (`gl/scene.rs:287`).

**Strengths** Every stage has a memory and a from-scratch reference checked in tests; reuse is exact (bits/hashes), so no stale-frame bugs reach users; `kept` counters in `stats.json` show what was reused.

**Weaknesses / pitfalls** The command hash includes the rect, so a moved node is a "new" command at every stage after layout (scene, diff, glyph check, quads, upload) even if only its position changed; the "rest rebuilt after a count change" rule in `KeptQuads` turns a glyph entering a clip into a rebuild of all later quads; several O(commands) passes per frame remain; scale != 1 defeats sharing entirely (every command new each frame) (guess: a device application runs `unscaled`, so the device did not pay this).

**Knobs** `ZELAZO_LAYOUT_MEMORY=0`; `Raster::{Checked, Incremental, OnDemand}` (`crates/zelazo-test/src/harness.rs:39-50`; a window uses `OnDemand` on GPU, `Incremental` on CPU, `window.rs:195-200`); `WindowOptions::unscaled`.

### G11 Scrolling

**Comparison:** egui: a full frame per scroll step, `show_rows` for virtual lists. zelazo: no view rebuild, but placement, scene, diff and quads scale with all rows of a non-virtual list. With virtual lists on both sides zelazo should win; with a plain 400-row list it is at parity per frame (about 1.9% CPU per frame each).

#### egui

**What it does**
- `ScrollArea` stores the offset in memory; content is built every frame at the shifted position inside a child `Ui` with its own clip rect (`containers/scroll_area.rs:909`). A scroll step = a normal full frame.
- `ScrollArea::show` builds ALL content every frame; shapes outside are culled only at tessellation (galleys of all rows are still laid out/looked up). `show_rows(row_height, total_rows, ..)` / `show_viewport` give the visible range so the app builds only visible rows (`scroll_area.rs:1087-1118`, `:1124`).
- Kinetic scrolling and wheel animation call `ctx.request_repaint()` every frame while moving (`scroll_area.rs:975-1022`, `:1268`), so a fling runs at display rate until velocity reaches zero.

**Where**: `egui-0.37.0/src/containers/scroll_area.rs`.

**Cost per frame**: full frame (G2-G9) + new galleys/glyphs for rows entering the viewport. With `show_rows`: O(visible rows); with `show`: O(all rows) CPU.

**Strengths**: `show_rows` virtualization is trivial for fixed-height rows; scrolling never invalidates caches of rows still visible (galley keys do not include position).

**Weaknesses / pitfalls on weak GPUs**
- Measured on the i.MX6 (port app): list of 400 patients scrolled at 29 fps at 55% app CPU - full-window redraw per step, plus per-row clip/texture breaks.
- No GPU scroll (no blit of the previous frame, no layer caching).
- Variable-height rows need own virtualization.
- (from a device application) the port does not use `ScrollArea` for touch lists: an own `Flick` with own kinetic model and visibility check skips rows outside the list rect, and clipping only where needed.

**Knobs**: `ScrollArea::show_rows`, `show_viewport`; `Spacing::scroll` (kinetic, rubber band); `ScrollArea::scroll_bar_visibility`, `animated`.

#### zelazo

**What it does** Wheel/drag -> `Harness::scroll_at` finds the innermost scrollable box under the point from the last layout's `hit_chain` (`crates/zelazo-test/src/input.rs:364-401`) -> `scroll_to` stores the f64 offset in `UiStore`, rebuilds the view only if it read that node's scroll, marks dirty, dispatches `on_scroll` if handled (`input.rs:431-442`). Flicks glide on the app clock (`Harness::fly`, `crates/zelazo-test/src/pan.rs`). Scroll bars are commands added after the subtree (`memory.rs:288-311`). Offsets are clamped after layout (`render.rs:298-325`).

**Cost per step (non-virtual list of N rows, no view rebuild)**: layout: no solve, but the scrolled node and all N rows placed again (O(N)); scene: every row node repainted (new commands for all N rows, theme resolve cached per frame, `String` clones of texts); diff: all N row commands changed, damage coalesced to about the viewport; glyph check: each row's text shaped-cache lookup + set insert; render thread: every row command rebuilt into quads (off-window ones skipped cheaply), quad count changes as rows cross the edges -> rest rebuilt; upload of the changed span; scissored redraw of the viewport; copy of the viewport to the window. With `virtual_list`/table only visible rows exist (O(visible)).

**Device numbers** 400-patient list (non-virtual in the port): 31-33 fps at 63.5-66% app CPU vs egui 29 fps at 55%; per-frame CPU parity (1.90 vs 1.89 %/frame); cpu renderer 8 fps, cpu-gl 7 fps (raster bound, app ~100%).

**Strengths** No view rebuild per scroll step; f64 offsets exact for millions of rows; virtual widgets (`virtual_list`, `table` with `RowBlock`, `tree_view`, `code_editor`) build only visible rows; wheel coalescing.

**Weaknesses / pitfalls** O(all rows) at layout placement, scene, diff and quad build for a non-virtual list; no clip culling in the scene builder (proposed in iteration 1, not done); every row's commands change hash because the rect is in the hash, so nothing downstream can reuse position-shifted content (no "translate" fast path).

**Knobs** Use `virtual_list` for long lists (port proposal); `Element::scroll_to`, `Pan::Scroll` for drag scrolling; protocol `window {wheel}` to reproduce a real wheel.

### G12 Animation

**Comparison:** egui: `animate_*` request repaints and every step is a full frame. zelazo: the animator recolours and `Polyline::spinning` turns lines without view or layout, with damage only over the spinner. zelazo wins when the app uses these; a hand-made spinner that rebuilds the view each frame loses (18-19% vs 11% CPU).

#### egui

**What it does**
- `ctx.animate_bool*` / `animate_value_with_time(id, target, time)` keep per-`Id` state in an `AnimationManager`, compute the value from `input.time`, and call `request_repaint()` while the value differs from the target (`context.rs:3709-3797`, `animation_manager.rs:30-110`). Time step clamped by `stable_dt`; value animation adds half of `predicted_dt` to aim at the presented frame (`animation_manager.rs:55,98`).
- No animation timeline, no compositor-side animation: each animation frame is a full frame (G2-G9).
- Rate: as fast as the loop goes; on Wayland paced by frame callbacks (G1), on X11 by vsync.

**Where**: `egui-0.37.0/src/context.rs:3700-3800`, `src/animation_manager.rs`, `widgets/spinner.rs:40`.

**Cost per frame**: identical to any full frame of that screen.

**Strengths**: animations stop by themselves and the app goes idle; trivially composable.

**Weaknesses / pitfalls on weak GPUs**
- A tiny spinner = full-window frames at display rate. Measured on the i.MX6 (port app, own spinner at `request_repaint_after(33 ms)`): 30 fps at 11% app CPU.
- `request_repaint()` (not `_after`) inside the animate helpers means each change also queues the extra settle frame.

**Knobs**: `Style::animation_time`; `animate_*_with_time`; `ctx.clear_animations()`; own frame-rate cap via `request_repaint_after` (from a device application: own spinner 33 ms per step, `animate_value_with_time` for transitions).

#### zelazo

**What it does**
- Colour transitions: nodes with a `motion` style get their fill/stroke/text/line/shadow colours interpolated by the `Animator` between the built list and the renderers, keyed by (node, part), appear/disappear fades with ghosts in the list only (`crates/zelazo-scene/src/animate.rs:152-245`); a running transition asks for the next frame at `now + 16 ms` (`animate.rs:15, 244`) via `Harness::next_animation_ms` (`crates/zelazo-test/src/render.rs:54-63`).
- `Polyline::spinning(Spin::new(turn_ms, steps))` (`crates/zelazo-ir/src/shape.rs:47-126`): the line is laid out and built once; `turn_lines` rotates its points to the current step's angle each frame and asks for a frame exactly at the next step (`crates/zelazo-scene/src/spin.rs:10-43`); steps set the frame rate (30 steps of a 1 s turn = 30 fps).
- App-driven animation: `Task::after` timers or `ViewCx::appearing` (`cx.rs:290`), which rebuild the view (and everything downstream) per tick.

**Cost per frame of a spinner** With `Spin`: `render_frame` still runs (layout early-out, scene with nothing marked, animator scan of all commands, new `Command` for each turned line with rehash, diff, damage = arc bounds), then on the GPU only the segment quads of the arc are rebuilt and uploaded, scissored redraw and copy of the arc's box. Device: 30 fps at 12% app CPU (11-12%) vs egui 11%. Without `Spin` (port rebuilds `busy_indicator` with a `turn`): 30 fps at 18-19%; host profile ~1M Ir/frame: view 258k, scene 319k (of it `Theme::resolve` parsing `token/NN` 66M total), drop of old tree 163k, layout 163k.

**Strengths** Spinner and colour transitions need no view/layout work; frames are requested only when the animation actually moves (step-quantized), idle after the transition ends.

**Weaknesses / pitfalls** Any other animation (position, size, progress, opacity) requires view rebuilds through timers; even spin frames pay the fixed O(commands) passes (G10); segment quads of an arc are expensive per pixel on GC2000.

**Knobs** `Spin { turn_ms, steps }`; theme motion tokens (`Motion::Ease { duration_ms, curve }`, `Motion::Spring`); `frozen_clock`.

### G13 Startup

**Comparison:** egui: one small program and fonts in the binary, so its first frame is fast (0.21 s on the device). zelazo: more programs (cached as binaries now), lazy fonts and assets. egui wins; a low priority for the device right now.

#### egui

**What it does**
1. `run_native` -> winit event loop; on `resumed`: glutin display/config (first config matching depth/stencil/multisampling/transparency), window, GL context (3 attempts), surface, make current, set swap interval (`glow_integration.rs:1166-1340,1395-1470`).
2. `glow::Context` from `get_proc_address`, `Painter::new`: query version/`MAX_TEXTURE_SIZE`, compile and link ONE vertex + ONE fragment shader, create VBO/IBO/VAO (`egui_glow-0.37.0/src/painter.rs:141-273`, `glow_integration.rs:287-302`).
3. App creator closure (`cc` has `gl`, `egui_ctx`); `max_texture_side` handed to egui-winit (`glow_integration.rs:338-343`).
4. First pass: `Fonts::new` parses the font definitions (bundled fonts compiled into the binary, no file I/O unless system fonts) and creates the atlas (width = max texture side, 32 rows) (`context.rs:583-648`, `glyph_atlas.rs:220-227`).
5. First frame rasterizes every glyph on screen, grows the atlas (each growth = full re-upload), uploads it fully with `glTexImage2D`.
6. `outstanding: 1` -> a second frame follows immediately (`context.rs:383`).

**Where**: `eframe-0.37.0/src/native/glow_integration.rs`, `run.rs:459-497`, `egui_glow-0.37.0/src/painter.rs:141`.

**Cost**: dominated by EGL/context creation, the first glyph rasterization and atlas upload; shader compile is a single tiny program.

**Strengths**: nothing loaded at runtime besides fonts in the binary; 1 program; no pipeline cache needed.

**Weaknesses / pitfalls on weak GPUs**
- Measured on the i.MX6 (port app): first frame 0.21 s.
- Glyph warm-up is paid again for every new screen with new sizes (G4); no preload API.
- (from a device application) without `XDG_RUNTIME_DIR` and `WAYLAND_DISPLAY` eframe exits within a second with nothing useful logged; Vivante `libEGL` needs weston-imx's `wl_viv`/`wl_drm` globals and segfaults otherwise.

**Knobs**: eframe features (`default_fonts`, `system_fonts`, `accesskit`, `wgpu` off to save binary/startup); `NativeOptions::viewport`, `centered`, `persist_window`, `persistence_path`; `glow_options.shader_version`.

#### zelazo

**What it does** `run_app` (`crates/zelazo-shell/src/window.rs:422-435`): `Shell::new` (winit event loop), thread pool, `Runtime::new` builds the first view once (b939f13), harness (shared text engine, bundled fonts), `Shell::run` sets the program cache dir, font policy, wakers (`window.rs:349-409`). On `resumed`: window created hidden, with a fixed winit theme when undecorated to skip sctk-adwaita's 100 ms portal wait (`crates/zelazo-shell/src/gfx.rs:79-84`); renderer chosen (G15); glow: EGL context, frame program, scene programs Fast and Plain (others lazily), atlas texture, YUV converter; the startup report prints timings ("context N ms, frame programs N ms, scene programs N ms", `crates/zelazo-shell/src/glow.rs:62-93`); window shown after the AccessKit adapter attaches (`window.rs:206-216`); first frame.
- Program binary cache (`crates/zelazo-gpu/src/gl/cache.rs:1-56`): `glGetProgramBinary` files named by hash of driver strings, level, sources, attributes; GLES2 needs `GL_OES_get_program_binary`.
- Theme TOML parsed once (4883c7d); SVGs and PNGs lazily (G7).

**Device numbers** First frame 0.87 s originally (0.79 with bundled fonts only) vs egui 0.21 s; GL context 60 ms, frame programs 45 ms, scene programs 205 ms before the cache; with the cache programs 247 -> 2 ms, first frame 874 -> 463 ms; with portal fix and lazy system fonts 401 ms; latest 380 ms vs egui 234-255 ms; list screen first frame 525 ms vs 254 ms (stages: view 58 ms, layout 29 ms, scene 16-22 ms). Startup CPU profile: kernel 31% (dcache flush, page zeroing), port fluent i18n 12%, libxkbcommon 11.6%, toml ~4%.

**Weaknesses / pitfalls** Without a writable cache dir every start compiles programs (hundreds of ms on Vivante); the default cache dir is `~/.cache` (on the device pass a `/tmp` dir); first frame lays out and builds every node (no virtualization means O(rows) first frame).

**Knobs** `WindowOptions::gl_program_cache` (`GlProgramCache::{User, Off, At(dir)}`) / `ZELAZO_GL_PROGRAM_CACHE=0|off|<dir>` (`crates/zelazo-shell/src/options.rs:70-101`); `bundled_fonts_only`, `system_fonts_at_start` / `ZELAZO_SYSTEM_FONTS`; `WindowMode::{Borderless, Fullscreen}` (fixed theme, no portal wait); `ZELAZO_QUIET=1` (no startup report); `startup_report` callback.

### G14 Memory

**Comparison:** egui: a wide RGBA atlas on CPU and GPU, per-frame mesh allocations. zelazo: per-node parallel memories, a 4 MiB R8 atlas and the frame texture. egui is a few MiB lighter (36-37 vs 40-49 MiB).

#### egui

**What it does / main consumers**
- Font atlas: RGBA8, width = `GL_MAX_TEXTURE_SIZE` (cap 16384), height power of two from 32; one CPU copy (`ColorImage`) + one GPU copy; a full clone during full uploads (`texture_atlas.rs:209`). Reset at 80% fill (`fonts.rs:181-185`). Guess for GC2000 (8192 wide): 8 MiB per copy at 256 rows.
- User textures: RGBA8 4 B/px on the GPU; the app usually keeps its `ColorImage` too. Freed when the last `TextureHandle` drops (`textures.rs:72-80`) - GL delete after the frame that drew it (`painter.rs:374-377`).
- Galley cache: only galleys used in the previous pass (`galley_cache.rs:250-256`).
- `Memory::data`: not GC'd by use; `max_bytes_per_type` 256 KiB only bounds the persisted serialization (`util/id_type_map.rs:410-417`).
- Per-frame transient: shape vectors, `ClippedPrimitive` meshes (new allocations every frame), GL buffers re-specified per draw (driver may hold several orphaned copies, guess).
- Glyph bitmaps cache maps (`outline_glyphs`, `raster_glyphs`) cleared with the atlas.

**Where**: `epaint-0.37.0/src/texture_atlas.rs`, `text/glyph_atlas.rs`, `textures.rs`; `egui-0.37.0/src/util/id_type_map.rs`.

**Cost per frame**: allocator churn for shapes/meshes each frame; no growth in steady state.

**Strengths**: small, bounded caches; no retained scene graph.

**Weaknesses / pitfalls**: the atlas is wide RGBA even for gray glyphs; growth/reset spikes; (from a device application) at native scale > 1 the first frame reports a ~20000x20000 point window (issue #8829) - window-sized textures must be capped at `max_texture_side`. Measured on the i.MX6 (port app): peak RSS 36 MiB.

**Knobs**: `Options::reduce_texture_memory`; drop `TextureHandle`s; `ctx.forget_all_images()` (loaders); `ctx.memory_mut(|m| m.data.remove..)`.

#### zelazo

**Main consumers**
- GPU: glyph atlas 2048^2 x 1 B = 4 MiB (`scene/mod.rs:22-23`); canvas texture = window size x 4 B (1024x1280: 5 MiB) plus the EGL back buffers; one RGBA texture per image / SVG size / video source (freed when not drawn in the previous frame); instance VBO power-of-two of quads x 80 B (x 528 B per quad on GLES2: 1024 quads = 528 KiB); overlay renderer with its own atlas when F12 is used (`glow.rs:175-183`).
- CPU: previous and current `Node` trees (old one freed on `zelazo-discard`), handler maps, `LayoutMemory` (taffy tree, styles, boxes, contents digests), `Placed` layout (`Arc<NodePath>` per node), `SceneMemory` (`Seen` per node, kept commands), the shared display list, `Animator` maps, `KeptQuads` + `Quads` vectors, text caches (two generations, up to 64k entries each cache, turn after 8192 new), `GlyphCheck` set (up to 65536 hashes, then cleared, `crates/zelazo-raster-cpu/src/glyphs.rs:18-45`), `SvgAssets.drawn` and decoded PNGs (never evicted), the CPU frame only when a screenshot was asked (`Raster::OnDemand`) or the CPU path is used (frame + spare buffer).
- Binary: armv7 48.6 MB with wgpu+glow, 43.9 MB glow only.

**Device numbers** Peak RSS 45-49 MiB originally vs egui 36 MiB; 41 MiB after the program cache; 40-40.6 MiB (45.0 on the list) vs egui 36.4-37 MiB. Atlas 512 instead of 2048 did not change RSS (GPU memory is not in VmHWM).

**Weaknesses / pitfalls** Many parallel per-node structures (tree, contents, layout boxes, placed nodes, scene `Seen`, commands, quads) each sized by node count; caches without eviction for images/SVG; GLES2 vertex expansion multiplies the VBO.

**Knobs** Cargo features to drop wgpu; `bundled_fonts_only` (no fontique collection); `SharedAssets::remove`; nothing for atlas size or cache limits.

### G15 Backends and fallbacks

**Comparison:** egui: glow or wgpu chosen at build time, no CPU renderer. zelazo: wgpu, glow (GLES3, GL 3.3, GLES2), CPU and cpu-gl, chosen at build time by cargo features and at run time by `Renderer` / `ZELAZO_RENDERER`. zelazo has more options.

#### egui

**What it does**
- Renderers in eframe 0.37: `Renderer::Glow` (egui_glow over glutin, GL 2.0+ / GLES 2.0+ / WebGL) and `Renderer::Wgpu` (egui-wgpu). Chosen at compile time by features `glow` / `wgpu` (default features include `wgpu`, not `glow`); if both are built the default is wgpu, otherwise the only one built; `NativeOptions::renderer` selects at runtime among built ones (`eframe-0.37.0/src/epi.rs:620-654`, `Cargo.toml` features).
- No CPU renderer in eframe. (egui_kittest renders snapshots via wgpu; a software GL like llvmpipe is the CPU path.)
- GL version handling: shader dialect from `GL_SHADING_LANGUAGE_VERSION` (`shader_version.rs`); context attempts default -> GLES -> compatibility (`glow_integration.rs:1859-1885`); EGL vs GLX by `ApiPreference::FallbackEgl`; `egui_glow` refuses GL < 2.0 (`painter.rs:160-165`).
- Windowing: winit with features `x11`, `wayland` (eframe features).

**Where**: `eframe-0.37.0/src/epi.rs:597-654`, `src/native/run.rs:459-540`, `Cargo.toml [features]`.

**Strengths**: glow runs on GLES2 hardware where wgpu does not (GC2000 has no GLES3/Vulkan); same egui code on both.

**Weaknesses / pitfalls**: no automatic fallback from wgpu to glow at runtime (both must be built and the app must choose); under Xvfb glow picks GLX (no buffer age) (from a device application).

**Knobs**: eframe features `glow`, `wgpu`, `wgpu_no_default_features`, `x11`, `wayland`; `NativeOptions::renderer`; `glow_options.hardware_acceleration` (`Required`/`Preferred`/`Off`); `glow_options.shader_version`. The device application: `default-features = false, features = ["default_fonts", "glow", "x11", "wayland"]`.

#### zelazo

**What it does**
- `Renderer` (`crates/zelazo-shell/src/options.rs:27-68`): `Auto` (default), `Gpu` (wgpu), `Glow`, `Cpu` (vello_cpu frame into softbuffer), `CpuGl` (vello_cpu frame uploaded to a GL texture by glow); `ZELAZO_RENDERER=cpu|cpu-gl|gpu|wgpu|glow` overrides only `Auto` (`options.rs:50-57`).
- `Auto` order (`crates/zelazo-shell/src/gfx.rs:57-180`, `wgpu_painter.rs:21-93`): wgpu (Vulkan, GL, ...) -> if no adapter, or the adapter is known to leave the window blank (Vivante GL, `gpu.blank_window()`), glow -> CPU. A wgpu surface with only sRGB formats keeps the CPU frame presented through `FramePresenter` (`wgpu_painter.rs:63-69`).
- glow levels tried in order GLES 3.0, desktop GL 3.3, GLES 2.0 (`GlLevel::ALL`), each must create a context and build the programs (`glow.rs:40-60`); `ZELAZO_GL_API=gles3|gl|gles2` forces one. EGL only (glutin), Linux/BSD.
- Cargo features: `zelazo-shell` `default = ["wgpu", "glow", "wayland-csd", "live"]` (`accessibility` is opt-in), `wgpu = ["zelazo-gpu/wgpu"]`, `glow = ["zelazo-gpu/glow"]` (`crates/zelazo-shell/Cargo.toml`); `zelazo-gpu` `wgpu = ["dep:wgpu", "dep:pollster"]`, `glow = ["dep:glow", "dep:glutin", "dep:raw-window-handle"]`; the CPU renderer is always built. Asking for a renderer not built fails with an error naming the feature (`gfx.rs:108-111, 149-162, 233-237`). wgpu 30 with vulkan, gles, dx12, metal backends.
- CPU renderer: vello_cpu 0.5 at the `Reference` SIMD level (`crates/zelazo-raster-cpu/src/level.rs`, `canvas.rs`); decision 71 in `docs/DECISIONS.md`, numbers in `docs/results/VELLO_CPU_SPIKE.md`.

**Device** wgpu GL on Vivante leaves the window blank, so `Auto` ends on glow; GLES2 is what i.MX6 gets in practice (measurements above are glow GLES2 with `GPU_VIV_EXT_RESOLVE=0`).

**Knobs** `WindowOptions::renderer`, `ZELAZO_RENDERER`, `ZELAZO_GL_API`, cargo features `wgpu`, `glow`, `accessibility`; port proposal: `default-features = false, features = ["glow"]`.

### G16 Debugging and measuring

**Comparison:** egui: inspection UI, paint stats, repaint causes. zelazo: overlay, per-stage times, reuse and renderer counters, the control protocol and env switches. zelazo gives more numbers; egui is easier to inspect visually inside the app.

#### egui

**What it does**
- `ctx.inspection_ui(ui)` (includes `PaintStats`: shapes by kind, text vertices, clipped primitives, vertices, indices), `ctx.texture_ui`, `ctx.memory_ui`, `ctx.settings_ui`, `ctx.loaders_ui` (`context.rs:3807-4070`, `epaint-0.37.0/src/stats.rs:160-180`).
- `TessellationOptions::debug_paint_clip_rects` / `debug_paint_text_rects` paint clip rects and text rects (`tessellator.rs:2497-2499`, `:1612-1618`).
- Repaint causes: `ctx.repaint_causes()` / `RepaintCause` (file:line of the `request_repaint` caller, via `#[track_caller]`) (`context.rs:283`, `:2254`).
- `profiling` crate scopes everywhere (`profiling::scope!`), so puffin / tracy work with the profiling backend features.
- Frame time: `frame.info().cpu_usage` = time of `run_ui_and_paint` minus swap (`epi_integration.rs:437`, `glow_integration.rs:935-950`).
- `EGUI_INSPECTION` env var attaches the `egui_inspection` plugin (feature `inspection`) (`eframe-0.37.0/src/lib.rs:200-240`); `EFRAME_SCREENSHOT_TO` (feature `__screenshot`) saves the 2nd pass and exits (`glow_integration.rs:952-958`); `ctx.send_viewport_cmd(ViewportCommand::Screenshot)` -> `glReadPixels` of the next frame.
- `RUST_LOG=egui_glow=debug,eframe=debug` prints GL version/renderer/extensions, shader header, sRGB support, glutin config (`painter.rs:150-182`, `glow_integration.rs:1238-1275`).
- Draw-call count: `ctx.tessellate(output.shapes, ppp).len()` headless.

**Where**: as listed.

**Strengths**: everything needed to count shapes/vertices/primitives is public; headless `Context` runs without a GPU.

**Weaknesses**: no GPU timing, no per-draw stats, no overdraw view; `cpu_usage` excludes swap wait.

**Knobs (from a device application)**: headless harness timing `run_ui` and `tessellate` per screen (mean, p95) with fixed `RawInput`; render telemetry counted from a paint callback at frame end; GL A/B harness on surfaceless EGL (`EGL_MESA_device_software`) timing `paint_and_update_textures + glFinish` and hashing read-back pixels; on device `perf` of the UI thread to split app vs driver, `/proc` per-thread CPU; llvmpipe hides draw-call and texSubImage savings; never read GPU registers via `/dev/mem` on Vivante boards.

#### zelazo

**What exists**
- Debug overlay (F12, `WindowOptions::debug_overlay`, `ZELAZO_DEBUG_OVERLAY=1`): outlines of repainted regions, paint/present time, per-stage times (view, layout, scene, raster), nodes changed/placed, commands kept, renderer counters; drawn as a separate display list by its own renderer (`crates/zelazo-shell/src/session.rs:301-333`, `crates/zelazo-shell/src/overlay.rs`).
- `WindowStats` via protocol method `window` and `stats.window` (`crates/zelazo-test/src/window_stats.rs:24-79`): presented frames, uploaded bytes/regions, last/slowest paint us, present us, frame interval, backend, render thread, instances, glyphs, draw calls, atlas glyphs, textures, missing media, `stages {view_us, layout_us, scene_us, raster_us}`.
- `stats.json` per frame: nodes, commands, damage kind/regions/area %, `kept {changed_nodes, solved_nodes, placed_nodes, kept_commands}` (`crates/zelazo-test/src/render.rs:251-262, 423-450`).
- `SceneFrameStats` (`crates/zelazo-gpu/src/stats.rs:5-25`): drawn/skipped commands, instances, glyphs, instance bytes, draw calls, glyphs rasterized, atlas resets, textures, uploads.
- Startup report: system, environment variables in effect (`crates/zelazo-shell/src/startup.rs:30-39`), every backend tried with the error, context/program timings.
- From-scratch checks in tests: `Raster::Checked` compares repaint vs full render (`E-RENDER-003`), layout and scene memory vs scratch (`E-APP-005`), GPU vs CPU with tolerance.
- Tools: a device benchmark script (fps, app/compositor CPU per render path), `zelazo-bench` + `just stable_benchmark`, `perf record -e cpu-clock -F 4000` on the device, host callgrind.

**Knobs (all env vars)** `ZELAZO_RENDERER`, `ZELAZO_GL_API`, `ZELAZO_GL_PROGRAM_CACHE`, `ZELAZO_RENDER_THREAD=0`, `ZELAZO_PARTIAL_PRESENT=0`, `ZELAZO_SYSTEM_FONTS=0|1`, `ZELAZO_CARET_BLINK=0`, `ZELAZO_CLOCK=frozen`, `ZELAZO_DEBUG_OVERLAY`, `ZELAZO_QUIET`, `ZELAZO_PLATFORM=memory`, `ZELAZO_LAYOUT_MEMORY=0`, tests: `ZELAZO_TEST_SHOTS`, `ZELAZO_NO_GPU`, `ZELAZO_KEEP_SHOTS`. `WindowOptions` fields: `title`, `mode` (`Resizable|Fixed|Borderless|Fullscreen`), `unscaled`, `control`, `renderer`, `clipboard`, `steady_caret`, `frozen_clock`, `debug_overlay`, `single_thread`, `bundled_fonts_only`, `system_fonts_at_start`, `gl_program_cache`, `startup_report` (`options.rs:119-149`).

**Weaknesses** `draw_calls` counts runs once, not runs x scissored regions; no GPU timer queries; stages cover only the window thread.

### G17 Summary

#### egui

| Group | egui in ~10 words |
| --- | --- |
| G1 Frame scheduling | Event or repaint request -> redraw; idle sleeps; `request_repaint` = 2 frames |
| G2 Building UI | Immediate mode, all app code reruns; hashed `Id`s, state in `Memory` |
| G3 Layout | Single-pass cursor placement; previous-frame sizes; optional discard pass |
| G4 Text | harfrust shaping, cached galleys with meshes, skrifa+vello_cpu glyphs, RGBA atlas |
| G5 Shapes | CPU tessellation every frame, 1 px feathering AA, circle tables |
| G6 Clipping | CPU cull + integer `glScissor` per mesh; clip change = new draw |
| G7 Images | RGBA8 `TextureHandle`, deltas; full = `glTexImage2D`, partial = `glTexSubImage2D` |
| G8 GPU submission | One branch-free shader, 20 B vertices, 2x `glBufferData` + draw per mesh |
| G9 Presenting | Full clear, full redraw, plain swap; no damage, no buffer age |
| G10 Incrementality | Only galleys, glyphs, textures reused; geometry and pixels redone |
| G11 Scrolling | Full frame per step; `show_rows` virtualizes; kinetic repaints each frame |
| G12 Animation | `animate_*` requests repaint while moving; full frame each step |
| G13 Startup | Context + 1 program + fonts in binary; glyphs rasterized on first frame |
| G14 Memory | Wide RGBA font atlas (CPU+GPU), textures, per-frame mesh allocations |
| G15 Backends | glow or wgpu chosen at build time; no CPU renderer |
| G16 Debugging | inspection UI, PaintStats, repaint causes, profiling scopes, debug clip rects |

**5 biggest strengths**
1. True idle: no frame without input or an explicit request; repaint requests are cheap and thread-safe.
2. Tiny, portable GPU path: one GLSL program, works on GLES2 / GL 2.0 / WebGL1, nothing to compile at runtime beyond it; instant screen transitions (30 ms vs Qt's 1000 ms on the i.MX6, from a device application).
3. Steady-state CPU work in egui itself is small (pass + tessellation well under 1 ms on an A53), and galleys carry ready meshes so text is nearly free once laid out.
4. Simplicity and debuggability: no retained tree, no invalidation bugs, everything (shapes, primitives, vertices) inspectable headless.
5. Feathering AA and pixel snapping give crisp UI without MSAA.

**5 biggest weaknesses (on Vivante GC2000 / i.MX6)**
1. No partial redraw: every frame clears, redraws and presents the whole 1024x1280 window, even for a spinner (fixable only with a patch: PR #8791).
2. Draw calls split on every clip-rect or texture change (50-160 per screen in the port), each with two `glBufferData` re-uploads; the GL driver is ~90% of the UI thread.
3. Fragment cost on every pixel: always blended, always a texture fetch, highp varyings when available, dithering on by default.
4. Nothing geometric is cached: full re-tessellation and full vertex upload every frame; full `glTexImage2D` for every video frame.
5. Repaint traps: `request_repaint()` = 2 frames, stock `Spinner`/`ProgressBar` and kinetic scroll run at display rate; glyph warm-up stalls the first frame of each new screen. Measured on the i.MX6: 400-row list scroll 29 fps at 55% app CPU; spinner 30 fps at 11%; first frame 0.21 s; peak RSS 36 MiB.

#### zelazo

| Group | zelazo in ~10 words |
|---|---|
| G1 Scheduling | winit Wait; redraw on change; one frame in flight on render thread |
| G2 UI build | Retained Elm view rebuilt per message; keys; memo moves subtrees |
| G3 Layout | taffy on own tree; digest changes; answer memo; touched placement |
| G4 Text | Parley shaping, 2-gen caches, skrifa+vello_cpu glyphs, 2048 R8 atlas, clear-all |
| G5 Shapes | One 80 B quad per shape; analytic SDF coverage per pixel |
| G6 Clipping | Per-fragment soft clip; vertex clamp for fast quads; no scissor |
| G7 Images | Named assets, lazy PNG/SVG, one texture per source, GPU YUV |
| G8 Submission | Runs per shader class+texture; 7 programs; GLES2 6x vertex expansion |
| G9 Present | Damage-scissored redraw into FBO, damaged copy, swap with damage |
| G10 Incrementality | Every stage memoized and checked; rect in hash breaks moved reuse |
| G11 Scrolling | No view rebuild; O(rows) placement, scene, quads unless virtual |
| G12 Animation | Animator recolors and Spin turns lines without view/layout |
| G13 Startup | Program binary cache, lazy fonts/SVG/PNG; 380 ms vs 234 ms |
| G14 Memory | Per-node parallel memories, 4 MiB atlas, canvas; 40.6 vs 37 MiB |
| G15 Backends | Auto: wgpu -> glow (GLES3, GL3.3, GLES2) -> CPU; cargo features |
| G16 Debug | Overlay, window/stats counters, stage times, scratch checks |

**5 biggest strengths**
1. True idle and damage tracking end to end: nothing runs without a change, and the diff's regions are honoured by the scene pass, the window copy and `eglSwapBuffersWithDamage`.
2. Every stage is incremental with an exact from-scratch reference checked on every test frame, so reuse is safe.
3. Scroll, hover, colour transitions, spinners and video frames need no view rebuild.
4. Shader program per quad class with a vertex-clipped fast class for boxes and glyphs, and pixels verified against the CPU reference.
5. Observability: per-stage times, reuse counters, renderer counters, startup report and env switches for every path.

**5 biggest weaknesses (why zelazo costs more CPU than egui per second)**
1. Content that moves is "new" everywhere: the command hash includes the rect, so a scroll of a non-virtual list repaints all rows in the scene, diffs them, reshapes/checks their text, rebuilds their quads and (after a glyph-count change) all later quads; there is no clip culling in the scene builder.
2. Several O(all commands / all quads) passes per frame even for a tiny change: scroll-bar splice copy of the command vector, animator map lookups, `turn_lines`, `kept_commands` count, glyph/asset checks, `Media::of` snapshot with locks, `KeptQuads` walk, `runs()` classification, and a full `DisplayList::scaled` rebuild when scale != 1.
3. GPU path specific to GLES2: 416 B and 4 vertices per quad, 5 highp vec4 varyings in non-fast programs, an atlas fetch even for fast boxes, draw calls multiplied by class switches and by scissored regions, and a mandatory second pass (FBO -> window copy) every frame.
4. Images: one texture and one draw-call break per image/SVG size, textures dropped after one undrawn frame (re-upload when scrolled back), media quads rebuilt every frame, whole-texture uploads.
5. No frame pacing: per-frame CPU is at parity with egui on the list scroll (1.90 vs 1.89 %/frame) but zelazo renders more frames (33 vs 29 fps), and the whole pipeline before the GPU runs on the window thread under a text-engine mutex shared with the render thread.
