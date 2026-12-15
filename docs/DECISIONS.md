# Design decisions

What was decided and why, as short facts. Open decisions are at the end. The numbers behind the decisions come from the spikes in `spikes/` (RADV RX 6700 XT only for `floor` and `iced`; for egui, GPUI, Rune and Xilem it was not confirmed that the GPU run really used the GPU and not lavapipe).

## Goals
Desktop first (GPU, integrated too), near-term plans: the other platforms (i.MX postponed, but not for long). Fast compilation and iteration, testability by AI (screenshots, dumps, control by id/idx), large data (lists, editor), video from 4 MJPEG cameras, pure Rust (cross-compilation without strange configurations, C only optional and dynamic), MIT/Apache license, very good debuggability.


## Decisions

| # | Area | Decision |
|---|---|---|
| 1 | Strategy | Own core from building blocks (winit, wgpu, parley, taffy, accesskit), not a layer over egui/Xilem |
| 2 | Renderer | One display list, wgpu backend first (SDF quads, glyph atlas, scissor/dirty region), CPU as a swappable backend; CPU is the reference renderer for screenshots, GPU verified with a tolerance |
| 3 | UI model | Typed Rust API + serializable IR; a DSL possible later as another IR source; hot reload through subsecond in dev |
| 4 | Control | JSON-RPC (Unix socket/stdio): `tree` (id, idx, role, rectangle, visibility, z-order, covered by, repainted), `screenshot`, `input` (click, typing, scroll, drag by id/idx/coordinates), `set` (changing a property live), `clock` (deterministic clock), `stats`; MCP adapter |
| 5 | Layout | Taffy + layers (stack/anchor, z-order) as a built-in concept; layout errors with the node id |
| 6 | Editor | A separate crate `text-core` (rope, line index, undo as an operation log, selections), Parley shaping only for visible lines; the code editor first (monospace, no wrapping), wrapping in the second step |
| 7 | State | One typed application state + a `Msg` enum; UI state (scroll, focus, cursor) in the framework's store by key; a `Msg` log with `replay` |
| 8-9 | Video and targets | `VideoSurface` + `FrameSource` (RGBA and YUV NV12/I420, sequence number); decoding is on the application side (see 61); pure Rust, C only optional and dlopen; cross-build (aarch64 Linux, Windows) in CI from the start |
| 10-11 | Widgets and styles | Layers: primitives -> base widgets -> composite; theme tokens (light, dark, neon), the look baseline modeled on egui-elegance; no animations by default (motion tokens, overridable per style); headless behavior primitives + look slots; no private magic unavailable to authors of custom widgets; custom drawing only through `Painter` |
| 13 | Application modes | Normal and mock: services as traits injected at startup, the mock driven by a scenario (RON/JSON, deterministic clock) or a session recording; a contract test mock vs live; mock only in dev/test (feature) |
| 14 | Screen sweep | An explicit screen registry (`Screen`/`ScreenGroup`, `--screen <id>`, preview binaries per group) + a crawler/`sweep` as a check; key `screen__state__theme`; a scale/resolution axis later |
| 15 | Screenshots | The CPU reference renderer is the source of truth for version comparisons |
| 16 | Errors | `Diagnostic { code, step, severity, node, message, hint, data }`, stable codes, `Result` with a step enum for unavoidable errors; panic in the UI forbidden; warning+ fails in tests with explicit exceptions per screen |
| 17 | Translations | By default typed keys generated from `.ftl` (build.rs) + pseudolocalization; a mode of searching by source text is also available |
| 18 | Threads | UI + render on separate threads in window mode, single-threaded in tests and headless; `Task<Msg>` on its own pool, the core without `tokio` (optional helper crate); check the `async-io` backend for `accesskit_unix` |
| 19 | Workspace | Many small crates (ir, theme, layout, text, text-core, scene, raster-cpu, gpu, behavior, widgets, app, shell, i18n, protocol, test, video), dependencies only downward; editing a crate above `ir` <= 1.5 s in dev (a test in CI, 3 s at the start) |
| 20 | Live changes | Level 0 data (theme from a file/`set`, no compilation), level 1 subsecond, level 2 fast restart with state restored through `replay` on an incompatible change; dev only (feature `live`); the library allows changing the theme in release, the decision to expose it belongs to the application |
| 21 | System | The `Platform` trait is the only way to the system (dialogs, clipboard, tray etc. as `Task<Msg>` with mocks); the IR models many windows (`WindowId`); they work as one `Runtime` with a view per window (`App::windows`, `App::window_view`): one state, update, clock and log, UI state, layout, scene and renderer per window |
| 22-24 | Performance | Hard assertions on deterministic counters in tests (idle=0 frames, recomputed nodes, dirty rects, draw calls, texture bytes, allocations), the same counters in `stats` and the overlay; `just stable_benchmark <ref>` on one machine: base, then branch, then a control block of base (A-B-A), builds cached per commit, results never, a report (table + `tmp/benchmark/<run>/`), warnings only, the decision is the human's |
| a11y/IME | AccessKit from the start from the same nodes as `tree` (role and name required, absence = `Diagnostic`), tests on the tree, no screen reader tests; the AccessKit adapter is the cargo feature `accessibility`, off by default (about 2.5 MB of D-Bus code on Linux that a device without a screen reader does not need), the tree with roles and names is always there; `text-core` knows preedit from the start, winit IME enabled, synthetic tests; CJK only a fontique fallback |
| 25 | Animations | Property tracks (opacity, translation, scale, color) sampled on the render thread (today on the window thread, see `TODO.md`), no layout animation in v1; an infinite animation must be declared, otherwise a `Diagnostic` and a failing idle test |
| 26 | Versioning | Data formats (protocol, tree/stats JSON, scenarios and recordings, theme file, translation keys) have a version number and reject unknown fields; until release (0.1) there is no backward compatibility at all: API, IR, protocol and formats change freely, without shims, old readers or version bumps; from 0.2 breaking changes are allowed but described in a changelog |
| 27-28 | Editor v1 | Rope, line index, virtualization, cursor and selection, undo/redo (operation log), clipboard, movement by characters/words/lines, mouse selection, line numbers, monospace without wrapping, simple search, preedit API; room for style spans in the model from the start; v2: multiple cursors, wrapping, regex, syntax coloring, block folding; the example editor has buttons "add N lines" and "generate N lines to clipboard" (N configurable, generator like in spikes/common) for manual performance verification |
| 30 | IR node | A closed enum of primitives (`Container`, `Text`, `Image`, `Video`, `Canvas`, `Polyline` for charts) plus general fields (role, name, description, state, `listens`, layer, layout, style); widgets are compositions of primitives and behaviors, not enum variants |
| 31 | Theme files | TOML for humans (comments, `extends = "dark"`, aliases `@color.x`, `format = 1`), JSON only for machines and the protocol |
| 32 | Layout result | A separate `Layout` structure next to the IR (rectangles, clips, layers, `z`, `hit_chain`, `covered_by`), not fields in nodes |
| 33 | Display list | A flat list of `Command` with the node key, `part` (shadow/fill/border/focus/content), clip and an xxh3 hash; the difference between frames by `(key, part)` gives damage regions or `Full` |
| 34 | Fonts | Noto Sans 400 and 600 and JetBrains Mono 400, static, trimmed to Latin with extensions, OFL, in the repo; tests do not use system fonts |
| 35 | Text on CPU | Glyph outlines (skrifa) as tiny-skia paths on the CPU; a glyph atlas on the GPU |
| 36 | Style inheritance | `foreground` and `typography` are inherited from the nearest ancestor (like CSS), `fill`/`border`/`radius`/`elevation` never |
| 37 | Events | `Element<Msg>` with `on_press`/`on_change`/`on_submit`/`on_scroll`; the builder adds the handler and `listens` together; `build()` separates the IR and the handler map and diagnoses inconsistencies (`W-APP-001`, `W-APP-002`) |
| 38 | Interaction state | `Interaction {hover, pressed, focus}` outside the view; the scene swaps colors for the `-hover` and `-pressed` variants of the theme (when defined) and draws a focus ring; a node marked `Style::part()` shows the state of the nearest node above it that listens (the box of a checkbox), so a control is one interactive node however many nodes paint it |
| 39 | `tree.json` | A flat list of nodes with `path`, `idx`, role, name, state, rectangle, `z`, `covered_by`, `repainted`, effective text style and diagnostics; `format: 1` |
| 40 | `examples/settings` | Three pages, validation, a confirmation dialog, a progress bar, 8 screen states |
| 41 | Protocol transport | JSON-RPC 2.0 over a Unix socket and stdio, one implementation for window and headless, MCP as a thin overlay; the transport tested by running `settings --stdio` in a test |
| 42 | HiDPI units | The tree, selectors and input points stay in logical units, damage, `stats` and screenshots in physical pixels (as Slint's MCP server); border widths and rectangle edges get snapped to physical pixels |
| 43 | GPU against CPU | No pixel differs by more than 64 levels, fewer than 0.1% by more than 24 and fewer than 1% by more than 4; a test that needs more gets its own override, the limits stay |
| 44 | Opacity | Multiplies the alpha of a branch without offscreen layers (overlapping children blend twice, as in egui and Slint's software renderer); real layers only when a design shows the double blending |
| 45 | SVG | resvg stays the SVG renderer |
| 46 | Input errors | Input that hit nothing in a window is not a `Diagnostic` (noise): a debug log and `last_refusal` in the overlay and `stats.window` |
| 47 | Debug overlay | F12, `--debug-overlay`, `ZELAZO_DEBUG_OVERLAY=1` and `window {"debug_overlay": true}` stay |
| 48 | Change detection | A 64-bit digest is enough (about 10^-6 a year at 10 000 changed nodes at 60 fps); no 128-bit digest, a window can check itself with `ZELAZO_CHECK_MEMORY=1` |
| 49 | `ViewCx::memo` | A text key plus `deps` compared by a 64-bit hash; no automatic row memo, list widgets already build only visible rows |
| 50 | Mock scenarios | `Scenario` is pure data in `zelazo-app`, unflagged; mock services and `--scenario` go behind the application's own `mock` feature |
| 51 | Still mode | Headless tests are not still by default and `clock_frozen` does not imply still; every stock widget that animates by itself honours `still()` |
| 52 | Screen description | `<screen>.elements.json` (`{format, elements: [{id, kind, text, rect, attrs}]}`) is published in this form for other repositories |
| 53 | Allocator | The framework keeps the system allocator (C only optional and dynamic); mimalloc is recommended to applications in `BEST_PRACTICES.md`, and the benchmarks measure zelazo with both (`zelazo-mimalloc`), so the difference is seen in every run |
| 54 | Explorer engine | One engine in `zelazo-test` over `Harness` (`Harness::explore`), so the same runs headless on mocks and in a live window over the protocol; it acts only on what a user can reach now: visible, not covered by a modal, not disabled, with a handler or scrollable; about a tenth of the steps act at a random window point; `monkey` stays beside it as the low-level mode (window resizes, regression seeds) |
| 55 | Destructive marks | A node marked destructive in the view (kept in the IR and `tree.json`) takes its whole subtree out of exploration; a `deny` list of selectors adds to it for one run; closing the application, external links and native dialogs are never acted on |
| 56 | Explorer oracles | Always the framework's invariants (panic, error diagnostics, `StaleMemory`, `RepaintMismatch`); by default general UI rules (focus on a hidden or covered node, a modal with no way out, a nameless control, overflow, focusables unreachable by Tab; a control that does nothing is a warning); optionally an application check over its state, which is where checks of services belong |
| 57 | Explorer steps | Guided by coverage: nodes not yet hit and actions that led to a new tree fingerprint weigh more; text fields get edge-case text or an application's generator per key; steps are recorded by node key, the report holds the steps, the failing rule, PNG and tree before and after, and coverage with the nodes never hit |
| 58 | Explorer on live data | Needs explicit `--live`, has step, time and rate limits, and refuses to start while nodes that look destructive (danger color, delete/reset-like text) are unmarked unless allowed; the same heuristic is a warning of every exploration, not a validator lint (a validator warning fails every test, and a word heuristic has false hits) |
| 59 | Turned nodes | `Style::rotate` draws the subtree upright into a layer and the layer turned, not every command turned in every shader: the scene groups the commands under a turned node into one `Op::Turned`, the CPU renderer draws the layer and turns it bilinearly, and wgpu and OpenGL show that same picture as a media quad, so the renderers agree by construction and the diff, damage, culling and hit list keep axis-aligned boxes; a turned subtree costs a CPU raster whenever it changes, which suits rotated labels, badges and dials, not large animated content |
| 60 | Test harness and compile time | `Harness<A>` is a typed shell over the non-generic `HarnessCore`, which drives the runtime through the object-safe `Driven` trait with messages as `AnyMsg`: harness code is compiled once, not once per application type of a test binary; helpers of the runtime that need no application type are free functions for the same reason |
| 61 | What the framework holds | zelazo is rendering, layout, input and UI; what exists elsewhere as a library (video and image codecs, containers, network streams, encoders) stays with the application. The framework offers the ways in instead, so an application can plug its own part in and optimize it: video frames from a decoder's own buffers (planes at any offsets and strides, shared ownership that hands a buffer back to its pool on drop), GPU-resident frames (`GpuSurface`, DMA-BUF import on OpenGL and Vulkan), the render device an application decodes on. The MJPEG decoder of `examples/camera_wall` (through imagia) is an application's decoder that shows this, not a framework crate |
| 62 | Key scopes | No `Element::scope`: an application that repeats one panel joins keys itself with `NodeKey::joined`; a scope would need every `cx` read and `Element::new` to know it, and keys that point out of the scope would be ambiguous |
| 63 | One-line text in a fixed box | `ContentOverflows` stays a warning whose hint names `Element::ellipsis`; clipping or ellipsis by default would change what existing views draw without a word |
| 64 | Native file chooser | The framework does not depend on `rfd`: `FileDialog` and `Task::pick_files` in `zelazo-app` run `zenity` or `kdialog` (no dependency), and the cargo feature `file-portal` (zbus) adds the desktop portal when both are missing, otherwise `DialogError::NoBackend`; an application may use `rfd` itself, as Slint applications do, through `Task::run` |
| 65 | Image codecs | `zelazo-raster-cpu` carries PNG only by default (screenshots need it); `jpeg` and `tiff` (imagia) are optional features that `zelazo-shell` and `zelazo` forward and enable in their default sets (`desktop`), and an application can bring its own `ImageDecoder` (`SharedAssets::add_decoder`); a JPEG photo is common enough that a one-line feature beats copying a decoder, but decoders stay out of the default core (decision 61)
| 66 | Disabled surfaces | The bundled themes define `surface-disabled` and `border-disabled` (light: `@color.background` and `@color.surface_variant`), which every disabled node takes, so an empty disabled field, dropdown or spin box looks disabled and not only its text; the same mechanism as the other `-disabled` variants, no field-only token |
| 67 | Width of a text field | `TextInput::width_chars(n)`, 20 by default: a least width of n `0` characters of the field's typography plus padding, so a field in a row is the same size empty and with a few letters, as a browser's `<input size>`; a column still stretches it and a very long text still widens it (a width fixed against the text would need the parent's direction, which a node does not know); widgets that size a field in pixels (`spin_box`) clear `min_size.width` |

## General rules

Always the newest dependency versions (`cargo add`, `cargo upgrade --dry-run`), a warning ends a test (exceptions explicit), panic in the UI layer is an error, every data format has a version number, source files at most 500 lines, reference screenshots are drawn by the CPU renderer and must be identical on x86_64 and aarch64. Text is parsed once at the input into types (`named_enum!`), logic does not match strings, and names of tokens and keys are constants (user request of 2026-11-13).

## Tools and examples
- `tools/data_storer`: a separate crate outside the workspace (axum, template `image-comparison` v1, modes `history`/`single`).
- `tools/visual`: screen sweep + upload to data_storer modeled on a visual comparison script (`just screens`, `ref`/`ref2`, tag `unstable` for nondeterministic views).
- `examples/`: `settings`, `editor`, `camera_wall`, `file_table`, `gallery`, `log_viewer`, `canvas_graph`, `dashboard`. Each example pushes on a different part of the framework, `gallery` and `settings` are the main source of screenshots for data_storer. Further uses (a player with a timeline, terminal, map, image editor) are not built yet.


## Open decisions (TODO decision)

Each item: what is still undecided, the current behaviour, how other toolkits do it, the recommendation. Finished and agreed items are removed (what was built is in `COMPARISONS.md`, the decision moves to the tables above). Claims about Qt, browsers, Flutter and GTK come from their documentation, the rest from the sources of Slint 1.18, egui 0.37 and iced 0.14.

Also open: crate names, editor scope (wrapping, bidi), verifying whether the GPU runs of egui/GPUI/Rune/Xilem really used the RX 6700 XT.

### Devices

17. **Device window** (`WindowMode::fullscreen`, `borderless`, touch): not yet tried on Weston with a real touch screen.

### Performance

21. **The cost of the checkbox's check mark.** Since the Material 3 check mark (5af4689) a checked checkbox has two more nodes, one `Element::line` per stroke, each with its own key, layout style, digest and point vector: callgrind, headless, CPU renderer, 06d5a5c -> now `cost_checkbox` (1000 checkboxes, half of them checked) 13.9 -> 17.2 M instructions a frame (+24%, about 6500 a checked checkbox, nearly all of it building the view and dropping the last one), `card_spot_2000` (a checkbox in every card) 103.8 -> 111.0 M (+7%); the laptop run of 2026-11-23 shows it as `cost_checkbox` 627 -> 543 fps on `cpu` and 46 -> 55% CPU on `vulkan`, `card_spot_2000` 60 -> 50 fps on `cpu`. Others draw such a mark inside the control's own painting (Qt's style, Flutter's `CustomPainter`, egui's `Shape::line` in the widget), not as nodes of a tree. Options: (a) keep two nodes; (b) a polyline that holds several strokes (the pen lifted between them, each with its caps), so the mark is one node, useful for icons and charts too; (c) a check mark as a part of the box's own style, drawn by the scene without nodes; (d) an SVG icon. Recommendation: (b), it halves the extra nodes without a widget-specific primitive. To decide: whether the extra cost matters enough to change the IR.

### Look

22. **The focus ring of a primary button in the light theme cannot be seen.** The ring is a 2 px stroke on the edge of the box (`focus_ring_offset` 0) in `color.focus_ring`, and in `light.toml` that is `#2b6be6`, the same as `color.accent`, the fill of a primary button: the `focused` cell of the gallery's States page is pixel for pixel the `rest` cell (also at scale 1.5). In dark (`#7aa7ff` on `#4f8cff`) it shows, faintly; neon's magenta on cyan shows well. Options: (a) `focus_ring_offset = 2` in the light theme, a ring outside the box with a gap of background as browsers draw `outline-offset` (every control's ring moves out by 2 px, also where controls touch: tabs, table rows); (b) a ring color with 3:1 contrast against both the accent and white (a dark blue such as `#0b2a6b`), which changes every ring of the light theme; (c) a second, inner line in `color.on_accent` on filled controls, as GitHub's Primer does for its primary buttons. Not changed, as the look of the ring is still open (`TODO.md`, Debugging and regression tooling).



### Scope





29. **Films in data_storer.** `--film` writes MP4 files to `tmp/films/<script>/` and they are handed over by hand. data_storer could keep them as a comparison of its own (a video per variant, played in step, the script next to it), so a link replaces sending files and two revisions of one film can be compared. Options: (a) leave films as files; (b) an upload of the frames as an image comparison per moment (what data_storer already shows); (c) a video kind in data_storer with synchronised playback. Not decided; for now (a).
