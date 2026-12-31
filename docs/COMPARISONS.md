# Comparisons with other toolkits

How zelazo compares with the toolkits it was measured against. Every row compares one element across the toolkits and zelazo, and every claim has evidence that can be checked from this repository; what cannot be checked is not claimed (a cell says `?`, or the row is not here). Performance numbers (frames, CPU, memory, build times) are in [results/DIFFERENCES_PERFORMANCE.md](results/DIFFERENCES_PERFORMANCE.md) (generated tables) and the discussion in [results/PERFORMANCE_ANALYSIS.md](results/PERFORMANCE_ANALYSIS.md); this file has what those do not: size of the code, programming model, widgets, testing, debugging, themes, features, and how egui and zelazo draw a frame.

## Evidence

| evidence | what it is | where |
| --- | --- | --- |
| spike | one cargo project per toolkit that implements the same scenarios (`idle`, `video`, `list`, `editor`, `widgets`) from one contract (`spikes/SPEC.md`), with the notes of whoever wrote it: `REPORT.md` (measurements, strengths, weaknesses), `WIDGETS.md` (what is stock), `TESTING.md`, `DEBUG.md`, `LIVE.md` (hot reload) | `spikes/{egui,iced,gpui,rune}/`; `spikes/slint/` has only the code (the `ui` and `idle` scenarios), `spikes/floor/` is raw wgpu and softbuffer, the cost of having nothing on top |
| measurement | raw results of the spikes and of the benchmarks of zelazo | `spikes/results/` (JSON, PNG, `compile.tsv`), `spikes/results-gpu/` (a real GPU), `benchmarks/results/*.csv`, all three ignored by git and so only on the machine that measured; the benchmarks are rendered into `docs/results/DIFFERENCES_PERFORMANCE.md` |
| source | the crate sources of the pinned version, read for a fact that no run shows (`egui-0.37.0/src/context.rs:2128` is that crate, file and line) | `~/.cargo/registry/src/index.crates.io-*/`, versions in the table below |
| zelazo | the code, the tests (named by the test function and its file) and the examples of this repository | `crates/`, `examples/` |

Not evidence, so not used: knowledge from memory, web searches, GitHub statistics (stars, issue counts, funding), and projects that are not in this repository. A comparison with a toolkit that has no spike (Slint beyond its `ui` scenario, Xilem, Dioxus, Qt, Svelte with Tauri) is only made where the performance tables measured it.

Pinned versions (what the spikes build, `spikes/*/Cargo.toml`): egui and eframe 0.37.0, iced 0.14, Slint 1.19.1, gpui-pre 0.3.14 with gpui-component 0.11.0, Rune at the revision in `spikes/rune/vendor/rune`, raw wgpu 31 for the floor; zelazo is this repository. Tables written against older versions say so.

## 1. The candidates in one sentence

| | model | renderer | evidence |
| --- | --- | --- | --- |
| **zelazo** | an IR tree of nodes with keys, taffy layout, a display list; widgets are functions returning `Element`; Elm (`App::update`, `view`) | vello_cpu (the CPU reference), wgpu (one instanced pass) and glow (OpenGL ES 2.0 and 3.0, OpenGL 3.3), both GPU renderers verified against the CPU | `docs/ARCHITECTURE.md`, `crates/` |
| **egui** | immediate mode: the whole UI is built every frame | wgpu or glow; a CPU path only through a third-party rasterizer | `spikes/egui/REPORT.md` |
| **iced** | Elm (state, `update`, `view`) | wgpu or tiny-skia (CPU) | `spikes/iced/REPORT.md` |
| **Slint** | declarative `.slint` files compiled by `slint-build`, glue in Rust | femtovg (GL), femtovg-wgpu, software (the spike builds these; Skia was not built) | `spikes/slint/Cargo.toml`, `build.rs`, `ui/` |
| **gpui** (gpui-pre, gpui-component) | entities and elements styled like Tailwind, built every frame with a layout cache | wgpu only, no CPU renderer | `spikes/gpui/REPORT.md` |
| **Rune** | one state value, a view function, a keyed retained tree, springs for animation | wgpu only (an instanced SDF pass), no GL or CPU renderer | `spikes/rune/REPORT.md` |
| raw wgpu (floor) | none: a window, a texture, a present | wgpu, softbuffer | `spikes/floor/REPORT.md` |

## 2. Amount of code

Non-empty lines of Rust without a blank line, counted with the command below. The spikes implement the same five scenarios from the same contract, so their size is roughly comparable; they include the scenario drivers and the test harness of each spike, so read them as an order of magnitude, not as a score.

```sh
find <dir> -name '*.rs' -not -path '*/target/*' -print0 | xargs -0 cat | grep -cv '^\s*$'
```

| project | lines | what is counted |
| --- | --- | --- |
| raw wgpu (floor) | 1 435 | `spikes/floor/src` |
| egui | 1 495 | `spikes/egui/src` |
| iced | 1 823 | `spikes/iced/src` |
| gpui | 1 017 | `spikes/gpui/src` |
| Rune | 1 165 | `spikes/rune/src` |
| Slint | 174 Rust + 82 `.slint` | `spikes/slint/src` and `ui/`, only the `idle` and `ui` scenarios |
| shared by all spikes | 546 | `spikes/common/src` (frames, data, recorder) |
| zelazo, 21 crates | 91 134 | `crates/*/src`, with the unit tests that sit in the sources |
| zelazo, integration tests | 37 053 | `crates/*/tests` |

zelazo is a framework, the others are used as a dependency: the 91 k lines are the cost of an own core (layout, text, display list, renderers, the harness and the protocol) that an application on egui, iced or Slint does not maintain. In return every stage can be read and changed in one repository. `Cargo.lock` of the workspace lists 531 packages (`grep -c 'name = ' Cargo.lock`); the spikes' package counts are the `packages` column of `spikes/results/compile.tsv`.

## 3. Build and edit speed

`spikes/results/compile.tsv` (measured 2026-11-11 on one machine by `spikes/tools/compile_bench.sh`, seconds; one edit rebuilds and links the spike):

| toolkit | clean dev | edit dev | clean release | edit release | dev binary MB | packages |
| --- | --- | --- | --- | --- | --- | --- |
| raw wgpu (floor) | 23.7 | 0.3 | 46.2 | 1.0 | 18 | 337 |
| egui | 33.5 | 0.4 | 31.3 | 1.0 | 41 | 471 |
| iced | 38.1 | 0.5 | 35.0 | 0.4 | 55 | 554 |
| Rune | 56.2 | 1.1 | 90.9 | 42.7 | 83 | 474 |
| gpui | 66.1 | 0.8 | 59.9 | 2.4 | 84 | 863 |
| zelazo | `just build-times` (`tools/build_times.sh`) measures the edit of every crate in the workspace; run it on the machine you compare on | | | | | 531 (workspace) |
| Slint | not in `compile.tsv`; the spike builds with `just`-less `cargo build` (the `.slint` compiler runs in `build.rs`) and has not been timed | | | | | |

The zelazo budget is an edit of any crate under about 3 seconds in dev; `docs/WORKFLOW.md` lists the pitfalls that broke it before (an edit of `zelazo-test` relinks one test program, `tests/all`, instead of ninety).

## 4. Programming model

| | state and view | identity of a node | animation | what the spike found |
| --- | --- | --- | --- | --- |
| zelazo | `App::update` / `view`, `Element` with a `key`; the tree is the IR that tests and the protocol read | a stable `key` (a constant), unique per tree, checked by validation; a view shown twice gets its own keys from `ViewCx::scoped` (egui: `Ui::push_id`) | `motion` in the style (ease, spring) for colours, opacity, translate and scale, run on the window thread without a view build | the view is built in full on a change unless the subtree is in `ViewCx::memo` (`ui_spot_5000` against `ui_spot_memo_5000` in `examples/benchmarks`); tree depth is limited to `MAX_DEPTH` (48, `zelazo-ir`) |
| egui | the application, the UI is rebuilt every frame | an `Id` from a hash | by hand (`animate_*`) | no dirty rects; ids are stored by the application (`Id::unique` in the spike); scroll offsets are `f32`, 1M rows x 22 px is past the precision (`REPORT.md`) |
| iced | Elm, `Message` enum, widgets implement `Widget` | runtime ids, widgets diffed between frames | `Animation` and a frame subscription | a custom `advanced::Widget` is easy (a virtual list in about 200 lines); no focus events on `text_input`; no mouse drag scrolling (`REPORT.md`, `WIDGETS.md`) |
| Slint | properties and bindings in `.slint`, Rust callbacks | element tree of the DSL | `animate` in the DSL | the spike has 82 lines of `.slint` and 174 of Rust for `idle` and `ui` |
| gpui | entities in a context, `Render` returns `div()`s | element ids | `AnimationExt`, springs | a hot patch of render bodies keeps state; a change of a struct layout breaks it (`LIVE.md`); the API follows Zed's snapshots, gpui-component pins one exactly (`REPORT.md`) |
| Rune | one state, handlers get `&mut S`, a keyed retained tree | keys | springs are first class, no work on the application side | one `String` per text area, whole-text reshape per key (1.4 s at 1 MB); Linux is second class (`REPORT.md`) |

A pattern that works in any of them and is what `BEST_PRACTICES.md` asks for: the services behind a trait, a mock for them, and the GUI reading a snapshot and sending intents, so that changing the toolkit replaces only the screens. In zelazo this is `zelazo_app::Scenario` (mock mode) and `Harness`.

## 5. Widgets out of the box

Stock means "in the toolkit's own crates" (or the nearest crate of the same project, `egui_extras`, `gpui-component`, `rune-kit`); third-party and "must write" are as the spike's `WIDGETS.md` says. zelazo: the functions of `crates/zelazo-widgets/src/lib.rs`.

| widget | zelazo | egui | iced | gpui-component | Rune kit |
| --- | --- | --- | --- | --- | --- |
| button, checkbox, radio, switch | `button` (`toggled` for one that stays on), `checkbox`, `radio`, `switch` | stock | stock (`toggler`); button has no focus ring | stock | stock |
| slider | `slider` (upright, logarithmic, ticks, fill from the start, from a value or none, round or bar thumb; a thumb taken beside its middle keeps that distance to the pointer, as in GTK and Qt; Shift slows the drag ten times, Escape takes it back; `fills` its row; `on_slide` tells when the value is let go, for a seek bar) | stock (no fill from a value, no ticks) | stock (`slider`, `vertical_slider`; no logarithmic scale) | stock | must write |
| range slider | `range_slider` (upright, logarithmic, ticks, a least gap; each thumb a Tab stop) | stock (0.37) | must write | stock | must write |
| spin / number input | `spin_box` (whole numbers; a held button goes on stepping, a draft left behind becomes the nearest value), `drag_value` (dragged, stepped or typed, with decimals, a unit and a range) | `DragValue` | must write | stock | must write |
| text input, password | `text_input` (undo by words, a held Backspace or Delete as one step, none for a secret; selection, clipboard also by Ctrl+Insert, Shift+Delete and Shift+Insert, primary selection, a limit of characters, alignment, IME only tested with synthetic input; cut, copy, paste and select all under the right button or a held finger with `with_text_menu` and `text_menu`), `input_group` for a prefix, a suffix and buttons in its box | stock | stock; no focus events | stock (rope based) | stock |
| text area, large text | `text_area` (aligned across and down; a word wider than the area goes on in its next lines; Home, End, Page Up and Page Down go by the wrapped lines, the caret keeps its column across shorter ones), `code_editor` (virtualized; find and replace with `find_bar`, the lines of a selection indented, commented, moved and copied by keys, the menu of a text field with `with_editor_menu`, also for a finger, which scrolls the text and selects after a hold or a double tap, colors of a syntax from the application, a text size of its own, the line of the caret tinted; `editor_typing` and `editor_5mb` in the benchmarks) | `TextEdit`: slow at 5 MB, 1.2 GiB | `text_editor`: 1.7 GB, 20 s to the first frame, no undo | `Editor` (line numbers, folding, search) | `TextArea`: String, 4.7 s per key at 5 MB |
| combo / dropdown | `dropdown` (arrows, letters typed as a word, long lists open at the choice), `combo_box` (typed text filters the options, free text or only an option, virtualized), both with sections under titles (`OptionSections`) | `ComboBox` | `pick_list`, `combo_box` | `Select`, `Combobox` | `Select`, `Combobox` |
| suggestions for the word at the caret | `with_completion` over `text_input`, `text_area` and `code_editor`, under the caret; the words of the document with `words_around`, ranked by `fuzzy_match` | `CompletionPopup` (0.38, over a `TextEdit`) | must write | `CompletionProvider` of its code editor | ? |
| menu bar, context menu | `menu_bar`, `context_menu`, `nested_menu` (a submenu stays open while the pointer goes to it across other items; GTK 4.22.5 waits 80 ms instead, `gtkmodelbutton.c`); a mark on what is switched on (`MenuItem::checked`); opened by the right button, the menu key or Shift+F10, walked by the arrows, which go on from the item under the pointer, and by the first letters of a name, and the focus goes back to where it was; access keys (`Menu::access_key`, `MenuItem::access_key`, `Element::access_key` of any button or label: Alt and the underlined letter, F10) | stock | must write | stock | context menu stock; no menu bar row on Linux |
| button with a menu, split button | `menu_button`, as a split button (an action and an arrow for the others) with `MenuButton::split` | `Ui::menu_button`; split must write | must write | stock (`DropdownButton`) | ? |
| tooltip | `with_tooltip`, `with_rich_tooltip` (any view, such as the keys of a shortcut); on anything, a disabled button or a label too, once the pointer rests, sooner right after another one and by the pointer on a wide or high element (both as GTK 4.22.5, `gtktooltip.c`), closed by a press, a key or the wheel | stock | stock | stock | stock |
| tabs | `tabs` (closed by their button or the middle one with `closable_bar`) | pieces; `egui_tiles` for closable tabs | must write | stock | stock (`TabStrip`) |
| an edge that fades where a band goes on | `fading_edges` around any scrolling node, `Tabs::fading_into`; all four edges, the color given | stock, top and bottom (`ScrollFadeStyle`, 0.38) | must write | bottom of the `MessageScroller` only (0.11.0) | ? |
| segmented choice, breadcrumb, badge, count on a control, keys of a shortcut | `segmented`, `breadcrumb`, `badge`, `with_count`, `key_caps` | must write | must write | stock (the `Segmented` variant of `TabBar`, `Breadcrumb`, `Tag`, `Badge`, `Kbd`) | ? |
| tree | `tree_view` (walked by the arrows and by the first letters of a label; many rows selected as in a table with `TreeView::selects_many`) | basic; `egui_ltreeview` | must write | stock | stock |
| table | `table` (rows that are a tree with `Table::tree`: marks, indent and arrow keys as in `tree_view`, the level told to a reader; a menu of a row, a header or the room below with `Table::hears_menu` (in `tree_view`, `virtual_list` and `virtual_grid` with their `hears_menu`); resizable, a double click on the edge of a column fits it to its cells in sight, sortable, columns moved by dragging and hidden, the titles walked by the arrows with one Tab stop (Enter sorts, Shift+arrow resizes, Alt+arrow moves), a header or an edge held at the side of the table scrolls it on, columns that share the width left by the others with `TableColumn::grows`, columns of numbers aligned to the far edge with `TableColumn::at_end`; letters go to a row by its name with `Table::hears_letters`; many rows selected by the pointer and the keys with `Table::selects_many`, by a rubber band with `Table::rubber_band`; or a grid as in a spreadsheet with `Table::selects_cells`: a cursor and blocks of cells by the arrows, Shift and a drag, cells edited in place with `Table::edits_cells`, columns that stand still with `TableColumn::frozen`, titles of the rows, fields under the titles, blocks copied and pasted as text with `cells_to_text` and `cells_from_text`; only the columns in sight of a wide one are built) | `egui_extras::TableBuilder`, virtualized | stock, fixed widths, not virtualized | `DataTable`, virtualized | `Table`, not virtual at 1M without a patch |
| virtual list | `virtual_list` (rows glide to a new place with `build_keyed` and the ones in view stay where they are while others come above them with `keep_rows_in_view`, as in GTK and browsers; rows of heights known beforehand with `row_heights`, or as high as their content with `measure_rows`, of which only the ones that come in sight are measured; lines that do not wrap scroll sideways with `row_width`), `virtual_grid`; many rows or cells selected by presses, keys and a rubber band with `build_many` | `show_rows` | must write (about 200 lines) | `List`, `uniform_list` | `virtual_rows` |
| a log or a chat that stays at its end until the user scrolls away | `ViewCx::keep_at_end` for any scrolling node, `VirtualList::keep_at_end`; both answer a new request with the newest and say whether they are there | `ScrollArea::stick_to_bottom` | `Scrollable::anchor_bottom` | `list` with `ListAlignment::Bottom` | ? |
| a place of its own for each content a list shows in turn | `ViewCx::scroll_place` (waits for a listing that comes in parts) | `ScrollArea::id_salt` per content | must write | ? | ? |
| told when something comes into view, some way ahead (the next page of a feed, a picture to load) | `Element::on_in_view` for any node, `Element::on_visible` for the rows of a virtual list | must write (`Ui::is_rect_visible` in the next frame) | `sensor` (also with a delay) | rows of a table or a list only (`load_more` with a threshold) | ? |
| collapsible section | `collapsing` (animated; the application keeps which are open) | `CollapsingHeader` (animated, remembers itself) | must write | stock | `Accordion`, `Collapsible` |
| split pane | `split_view` (a pane gets no smaller than its content with `keep_contents`; by the pointer, keys and a screen reader; mirrored from the right) | partial (panels) | `pane_grid` | stock | `SplitView` (2-3 panes) |
| a box the user resizes by its corner | `resizable` (within limits, also by the arrows, in height only) | `Resize` (the pointer only) | must write | ? | ? |
| the form of a view that has room (a toolbar with names, or with short ones) | `first_that_fits`, `ViewCx::measure` for the size of any element | must write (`Ui::available_width` against widths worked out by hand) | `responsive` gives the room, the needed width must be known | ? | ? |
| dock | `dock` (a tab goes between two others by the pointer or Ctrl+Shift+PageUp and PageDown, a crowded row scrolls, undock to a window, serializable layout) | `egui_tiles` 0.18 (a tab goes between two others, a crowded row scrolls by arrow buttons); `egui_dock` did not build on 0.37 | partial (`pane_grid`) | stock (`DockArea`; a tab goes before another, a crowded row scrolls) | missing |
| dialog, popup, toasts | `dialog`, `snackbar`, `drawer`, `floating_windows` (moved and resized by every edge and corner, also by the arrows on the title, collapsed, raised, anchored to a corner) | `Modal`, `Window`, `Popup` | must write; overlays | stock | stock |
| date, time, colour picker | `date_picker` (the week starts on any day; on request: arrows for the year, a range of days and days that cannot be picked, a dot and a note on a day, week numbers, the days of the months around), `time_picker` (as many hours in a row as `max_width` leaves room for), `color_picker`, `color_button` (opens the picker) | date (`egui_extras`), colour | third-party | stock | missing |
| charts | `line_chart` (areas, values under the pointer, axes that keep a range, labels of the application's own, ticks round in binary units for bytes), `sparkline` (for a cell or a tile), `bar_chart` (also below zero), `pie_chart` (also a ring) | `egui_plot` (third-party) | `canvas` or third-party | stock (line, bar, area, pie, ...) | missing |
| progress, spinner, a box for content still loading | `progress_bar`, `indeterminate_bar`, `spinner`, `skeleton` | stock, the spinner repaints forever; no skeleton | stock bar; the rest must write | stock (`Skeleton`) | bar and spinner stock |
| pages of a long result | `pagination` (the ends, those around the current one, gaps) | must write | must write | stock (`Pagination`) | ? |
| a line across the window about its state, a page for an empty list | `banner` (read out by a screen reader), `status_page` | must write | must write | stock (`Alert::banner`, `Empty`) | ? |
| a person or an account | `avatar` (a picture in a circle, or initials on a color of the name) | must write | must write | stock (`Avatar`, `AvatarGroup`) | ? |
| steps of a process | `stepper` (a done step goes back) | must write | must write | stock (`Stepper`) | ? |
| rich text, markdown | `rich_text`, `selectable_text` | `RichText`; markdown third-party | `rich_text`, `markdown` | `TextView` | `Markdown` |
| image, SVG, canvas | `picture_box`, SVG assets, `Polyline` and shapes | stock | stock | stock | stock |
| video (many streams) | `zelazo-video`: RGBA, NV12, I420, DMA-BUF planes | one texture per stream; `TextureHandle::set` allocates per update | `shader` widget works; `image::Handle` leaks | `RenderImage` BGRA copy per frame | NV12 modelled, no Linux import |
| on-screen keyboard | yes (application-drawn, with a page that pans) | must write | must write | missing | missing |
| a list of the shortcuts | `shortcut_list` (from the same table of commands, by group) | must write | must write | must write (`Kbd` draws the keys) | ? |
| command palette, a field that records a shortcut | `command_palette` (letters in any order of words, `fuzzy_match`; the same table answers the shortcuts, `command_for`), `chord_field` | must write | must write | palette stock (`command`), recorder must write | ? |
| undo of the whole document | `History` of `zelazo-behavior`: states, a drag as one step, whether it is as saved | `Undoer` | must write | `history` | ? |
| list the user reorders | long lists (`VirtualList::reorderable`): the selected rows by a drag, by a grip under a finger or with Alt+Up and Alt+Down, a line shows the place, and things from outside are dropped between the rows (`takes_dropped`); short ones (`reorder_list`): by a grip or with Up and Down on it, the others making room; held at the edge of its view it scrolls it (`Element::drag_scrolls_at_edges`, for any drag) | must write over its drag and drop | must write | must write over its drag and drop | ? |
| drag and drop | rubber band (scrolls its list at the edge), inside the window with `Element::carries`, `Element::on_drag_over` and `drag_picture` beside the pointer, a closed section, tab or branch opens under a drag that rests on it, Escape takes a drag back, files in; files out on X11 (`Task::start_file_drag`) | stock | pane grid only | wiring by hand | stock (files out on macOS and Windows) |
| accessibility | AccessKit (`accessibility` feature, off by default) | AccessKit | none stock | AccessKit | AccessKit |

Where zelazo is weaker: macOS is untested, there is no ecosystem (egui has `egui_plot`, `egui_tiles` and `egui_kittest`), gpui-component has about 75 components against zelazo's about 60 functions that return an element, layout and text among them (`crates/zelazo-widgets/src/lib.rs`). Slint is not in the table: it has no `WIDGETS.md` because its spike only builds the `ui` and `idle` scenarios.

## 6. Writing your own widget

| | how | what the spikes say |
| --- | --- | --- |
| zelazo | `fn widget(cx: &ViewCx, key, ...) -> Element<Msg>` composes nodes with styles from tokens; events through handlers; tested through `Harness` | the widget is data, visible in `tree.json` |
| egui | measure, allocate, interact, paint primitives, `widget_info` for AccessKit | a custom widget without `widget_info` is invisible to AccessKit and to kittest (`TESTING.md`) |
| iced | a function returning `Element`, or the `Widget` trait | the virtual list and the editor of the spike took 200-380 lines each and beat the stock widgets (`REPORT.md`) |
| gpui | `IntoElement` with `RenderOnce`, the `Element` trait for custom painting | `WIDGETS.md` |
| Rune | a struct with a builder | `rune-kit` is the model; no per-element state in the core (`REPORT.md`) |

## 7. Testing and debugging without a human

### 7.1. Testing

| | headless screenshot | tree | control | comparison | evidence |
| --- | --- | --- | --- | --- | --- |
| zelazo | the CPU renderer, no window server; identical on x86_64 and aarch64 (`docs/results/VELLO_CPU_SPIKE.md`) | `tree.json` with key, index and rect | by key or index over JSON-RPC and MCP (`--stdio`, `--mcp`, `--control`) | `tools/visual`, `just screens`, data_storer; golden files | `docs/DEBUGGING.md`, `docs/PROTOCOL.md`, `crates/zelazo-test`; a UI explorer (`Harness::explore`) and `monkey` act on what a user can reach and shrink a failure to a replayable test; scenario recorder `StepRecorder` and `tools/perf` for a full walk with timings |
| egui | `egui_kittest` renders to PNG on lavapipe with no display | AccessKit tree | by role and label; `egui_inspection` and `egui_mcp` drive a live window | snapshots that depend on the rasterizer | `spikes/egui/TESTING.md`, `REPORT.md` |
| iced | `iced_test` renders without a window server and bundles a font | `?` | selectors | `spikes/iced/tests/snapshots` | `spikes/iced/TESTING.md` |
| gpui | headless wgpu screenshot, no display server | element queries by id, role, label and value | a deterministic executor | PNG | `spikes/gpui/TESTING.md` |
| Rune | the real runtime and renderer run headless on a virtual clock | the element tree and the AccessKit tree | scripted pointer, keyboard, IME, paste, file dialog, drag and resize (`--snap`, `--tree`, `--script`) | 0 of 480 000 pixels differ between two renders | `spikes/rune/TESTING.md`, `REPORT.md` |
| Slint | `?` (not checked in this repo) | `?` | `?` | `?` | none |

### 7.2. Debugging

| | frame time and counters | what was repainted | GPU time |
| --- | --- | --- | --- |
| zelazo | `window` in the protocol: presented and lost frames, `stages`, `frames: true` for pacing and for what each frame was drawn for (messages, transitions by node, input), `views` in `stats` for what each view was built for; the F12 overlay, which also outlines what a user cannot read or reach; a slow frame told in one sentence with the stage, the message or node behind it and a hint (the log, `ZELAZO_SLOW_FRAME`, `slow_frames`), frames built for nothing, and an `update` or `view` that does not come back told of while the window stands still; every message and frame of a session written to a file with a summary (`--session FILE`); a startup log of every window | damage regions (CPU and GPU); idle is 0 frames | timestamp queries on wgpu and glow (`ZELAZO_GPU_TIME=1`); a screenshot of the window reads the GPU frame back with its distance from the reference |
| egui | none stock; debug options only in debug builds | full frame, no dirty rects | none |
| iced | no public frame, dirty-rect or draw-call stats; the devtools are an external tool (comet) built from git | tiny-skia tracks it, but scrolling repaints nearly all | none |
| gpui | a profiler, an overlay and an inspector ship in the core | whole window | no draw-call or GPU time counters without patching |
| Rune | frame, commit and interaction instrumentation in the framework; `Unchanged` frame detection | one instanced draw; no dirty rects mentioned | `?` |
| Slint | `?` | the software renderer repaints a fragment (`PERFORMANCE_ANALYSIS.md`) | `?` |

Sources: the `Weaknesses` and `Strengths` of each `REPORT.md` and `DEBUG.md`.

## 8. Limits

### 8.1. Interaction cases zelazo is tested against

Cases where toolkits are known to differ and which zelazo decided on purpose; each has a test (function name, file). The other toolkits are not compared case by case, because the demos that did that are not in this repository.

| case | zelazo | test |
| --- | --- | --- |
| text ending in an ellipsis after n lines | `TextOverflow::EllipsisAfter(n)` wraps and ends the n-th line in an ellipsis | `a_text_clamped_to_two_lines_is_two_lines_tall_and_draws_nothing_below_them`, `crates/zelazo-test/tests/all/text_overflow.rs` |
| a click after a long or distant press | a release on the pressed node clicks however far or long it went; a node with `on_hold` turns a long press into a hold, a list that scrolls by drag turns a move into a pan, a 4 px move still clicks | `press_and_release_in_stages_clicks_only_when_released_on_the_same_node` (`harness.rs`), `a_drag_scrolls_the_list_and_clicks_nothing_while_a_tap_still_clicks` (`pan.rs`), `hold.rs`, all in `crates/zelazo-test/tests/all/` |
| a key of an on-screen keyboard and the field's focus | a press focuses the button by default; `keeps_focus()` leaves the focus in the field | `a_key_that_keeps_the_focus_leaves_it_in_the_field_and_a_forwarding_row_hands_it_on`, `focus_on_press.rs`; `on_screen_keyboard.rs` |
| a dialog above content | order is layer first, then declaration; a click never raises anything; a modal hides what is under it | `paint_order_is_layer_first_then_document_order` (`crates/zelazo-layout/tests/layout/main.rs`), `a_modal_hides_everything_of_a_lower_layer_under_it_but_nothing_beside_it` (`crates/zelazo-layout/tests/hit.rs`), `the_pointer_does_not_reach_through_the_backdrop_of_a_dialog` (`covered.rs`) |
| a list of a million rows | `virtual_list`, f64 scroll offsets | `list_1m` in `examples/benchmarks`, row in `docs/results/DIFFERENCES_PERFORMANCE.md` |
| an animation and the window repainting | `motion`; the window wakes up only while it runs | `docs/results/PERFORMANCE_ANALYSIS.md`, scenario `animation` |
| a display scale other than 1 | the layout stays, the pixels grow | `a_display_scale_keeps_the_layout_and_paints_it_with_more_pixels` (`window_input.rs`), `at_a_fractional_scale_an_icon_is_drawn_at_the_size_the_display_shows_it` (`crates/zelazo-svg/tests/svg.rs`) |
| a problem in the UI | a `Diagnostic` with a code; a warning in a test is an error | `docs/DEBUGGING.md` |

### 8.2. Limits of zelazo

| limit | detail | evidence |
| --- | --- | --- |
| tree depth | at most `MAX_DEPTH` (48) levels; deeper is the diagnostic `TreeTooDeep` | `crates/zelazo-ir/src/validate.rs` |
| the view is built in full on a change | unless a subtree is in `ViewCx::memo`; layout, scene and validation compute only changed nodes | `ui_spot_5000` and `ui_spot_memo_5000` in `docs/results/DIFFERENCES_PERFORMANCE.md` |
| text through parley | plain Latin text is shaped by harfrust directly, other scripts and `TextAdvances::Pixel` themes go through parley; `card_full_500` stays the slowest scenario | `docs/results/PERFORMANCE_ANALYSIS.md` |
| glow has no CGL context | Linux and the BSDs (EGL) and Windows (WGL, compiled and not yet run on a real Windows); macOS uses wgpu or the CPU renderer | `docs/TODO.md`, `docs/results/PERFORMANCE_ANALYSIS.md` section 6 (glow through EGL) |
| one author, no ecosystem | `docs/DECISIONS.md` | |

### 8.3. Where the other toolkits stop (from the spikes)

| toolkit | limit | where |
| --- | --- | --- |
| egui | `TextureHandle::set` with wgpu allocates a texture per update, so 4 x 4k30 does not hold 30 fps; the stock editor never idles while focused (caret blink); no dirty rects | `spikes/egui/REPORT.md` |
| iced | stock `text_editor` at 5 MB: 20 s to load, 1.7 GB; per-frame `image::Handle` grows to GBs; tiny-skia: text cost depends on the clip bounds (830 ms against 50 ms) | `spikes/iced/REPORT.md` |
| gpui | no CPU renderer, panics at startup without a fallback font, no zero-copy video on Linux, 130 threads at start | `spikes/gpui/REPORT.md` |
| Rune | no software renderer, large text editing not implemented, video import on Linux missing, no pull requests accepted | `spikes/rune/REPORT.md` |

## 9. Against the goals of zelazo

| goal | zelazo | evidence | closest of the others |
| --- | --- | --- | --- |
| fast compilation and iteration | an edit of a crate is within the budget of `just build-times` | `tools/build_times.sh`, `docs/WORKFLOW.md` | egui and iced: 0.4-0.5 s per edit (`compile.tsv`) |
| an interface testable and debuggable by AI | tree, screenshots, key and index control, the explorer, scenarios with timings | section 7 | Rune (headless scripts, tree), gpui (queries), egui (kittest, mcp) |
| large lists and editors | a million rows and a 5 MB editor | `list_1m`, `editor_5mb` in `docs/results/DIFFERENCES_PERFORMANCE.md` | gpui (cheap virtualization); every toolkit needs its own editor for 5 MB (spikes) |
| video of many streams | YUV on the GPU | `video_4x1080p60`, `video_4x2160p30` in the same tables | egui with a native texture path (`REPORT.md`) |
| pure Rust, simple cross-build | no system library at link time apart from libc | `ldd` of the `benchmarks` binary (section 10) | egui, iced |
| widgets and ecosystem | **weak**: about 60 element functions, no third-party | section 5 | gpui-component (about 75), Slint std-widgets (not checked here) |
| community and bus factor | **the weakest**: one author | | everyone |
| accessibility | AccessKit, off by default | section 5 | egui, gpui, Rune |

## 10. Dependencies: building and running

Measured on a Linux x86_64 container (stable rustc, linker `clang` with `mold`) with `ldd` for what a binary links and `strings` for what it loads at run time.

| frontend | tools | system libraries when linking | notes |
| --- | --- | --- | --- |
| zelazo | rustc, cargo, optionally `clang` and `mold` | none: libc, libm, libgcc_s | cross: `just cross` (aarch64 through `cargo-zigbuild`, a Windows check); the `turbojpeg` feature of `examples/camera_wall` needs `cmake` |
| egui, iced | the same | none | wgpu and winit load libraries at run time |
| Rune | the same; `dx` (dioxus-cli) for hot patching | `libxkbcommon.so.0` | `spikes/rune/REPORT.md` |
| gpui | the same | `libxkbcommon-x11-dev` (the link fails without it) | the only spike that did not build without adding a package (`spikes/gpui/REPORT.md`) |
| Slint | the `.slint` compiler runs in `build.rs` | not recorded (no `ldd` of the spike was kept) | `spikes/slint/Cargo.toml` |

At run time all native frontends load libraries with `dlopen`, so a missing one stops the window, not the build:

| library | what for | missing means |
| --- | --- | --- |
| `libvulkan.so.1` and a Vulkan driver (Mesa RADV or ANV, NVIDIA, lavapipe) | wgpu on Vulkan | wgpu GL, then the software adapter, glow, and last the zelazo CPU renderer |
| `libEGL.so.1` and a GL or GLES driver | wgpu on GL, zelazo glow, egui glow, Slint femtovg | the GL backend does not start |
| `libwayland-client.so.0`, `libwayland-egl.so.1` | a Wayland window | X11 (XWayland) only |
| `libX11.so.6`, `libxcb.so.1`, `libXcursor.so.1`, `libXi.so.6` | an X11 window | no X11 window |
| `libxkbcommon.so.0`, `libxkbcommon-x11.so.0` | the keyboard | winit does not start; gpui links them, so a missing one means no binary |
| `libfontconfig.so.1` | system fonts (zelazo: a fallback in a window only) | bundled fonts only |

Without a GPU zelazo uses the CPU renderer (`ZELAZO_RENDERER=cpu`, chosen by itself when no adapter works) and, last in the wgpu plan, a software adapter (`ZELAZO_GPU_SOFTWARE=1`); the benchmark matrix covers `cpu`, `lavapipe` and `gl-software`. wgpu needs Vulkan 1.1 or GL ES 3.0 / GL 3.3; a GL ES 2 driver (Vivante GC2000) is not enough for it, which glow covers (`docs/results/PERFORMANCE_ANALYSIS.md` section 6). Window tests need Xvfb, `xdotool` and ImageMagick (`just test-window`); aarch64 tests need `qemu-user`; profiling uses `samply` and `perf`.


## 11. Themes and styling

Read in the sources of the versions named here; egui 0.37.0 and iced 0.14 are in the registry and the spikes pin them, gpui-component was read at 0.9.1 (the spike is on 0.11.0 now, so its column may have drifted) and Rune at the revision of `spikes/rune/vendor/rune`. Slint is not in this table: its sources are not in the registry of this machine, so its cells could not be checked. A cell the sources do not show is `?`.

| dimension | zelazo | egui | iced | gpui-component | Rune |
| --- | --- | --- | --- | --- | --- |
| built-in themes | 3: dark, light, neon (`Builtin`) | 2: `Visuals::dark/light` | 22 (Light, Dark, Dracula, Nord, Solarized, Gruvbox, Catppuccin x4, Tokyo Night x3, Kanagawa x3, ...) | default light and dark (`default-theme.json`); more JSON themes in the git repo? | `Kit::neutral(dark)` and the brand theme `themes/opencode` |
| follow the OS dark/light setting | yes: `Task::follow_system_theme(light, dark)` and `--theme system`, from winit `ThemeChanged` (Windows, macOS) and the XDG portal's `color-scheme` with the `system-preferences` feature (Linux) | yes, `ThemePreference::System` reads `raw.system_theme` every frame | yes, `system::theme_changes()` subscription, `Base::default(Mode)` | on request: `Theme::sync_system_appearance` called by the app | yes, `cx.system_dark()` re-runs the view |
| live switch without restart | yes, `Task::set_theme`, protocol `set` with a built-in or TOML theme | yes, `ctx.set_theme`, `set_style_of` | yes, `theme()` of the app | yes, `Theme::change` | yes, the kit is a value |
| color roles | 21 required: background, surface, surface_variant, on_surface(_muted), accent, secondary, danger, warning, success, info (each with its `on_` text color), border, focus_ring, shadow, selection; app tokens free | no primary/success: selection, hyperlink, `warn_fg`, `error_fg`, panel/window/faint/extreme/code fills | `Palette` of 6 (background, text, primary, success, warning, danger) -> `Extended` adds secondary, each with weak/base/strong and text pairs | ~135 `ThemeColor` fields: primary, secondary, danger, warning, success, info (each base/hover/active/foreground), per-component (button, list, table, tab, sidebar, scrollbar, title/status bar, chart) | ~70: bg/text/icon/border at several strengths, surface levels, success/warning/danger/info as `StateColors` |
| surface levels | background, surface, surface_variant | panel, window, faint, extreme, code | background weak/base/strong (`Extended`) | background, popover, sidebar, muted, list/table rows | surface base/weak/raised/float/disabled |
| typography | 5 required `type.*` (body, caption, title, heading, mono: family, size, weight, line height, spacing, italic), app adds more | `text_styles` map (Small, Body, Button, Heading, Monospace, named) | none in the theme (app default size) | font family/size, mono, `typography_tokens` | 12 `Type` styles |
| spacing, control sizes, density | `space.*` (xs..xl); control sizes as optional `space.control_height`, `control_padding_y`, `mark`, `switch_*`, `table_row`, `table_header`, `tree_row`, `tree_indent` (`ControlSizes`, `ViewCx::controls`; 32, 6, 18, 36x20/14, 26, 30, 24, 16 in the bundled themes), so a touch theme has 48 px targets; a table and a tree take their own `row_height` | `Spacing` (item spacing, button padding, `interact_size`, slider and combo widths) | per-widget `Style` | `spacing_tokens`, per-component `Size` xs/sm/md/lg | radius and numbers in the theme JSON |
| radii, borders | `radius.*` (sm, md, lg, full) or literal px, pictures and videos cut to them; border width per node (`Style::border_width`), default constant | corner radius per state, window and menu radius, strokes | per-widget `Style` | `radius`, `radius_lg`, `radius_tokens` | `Radius` |
| shadows / elevation | `elevation.*` (none, low, high), one layer | window and popup shadow | per-widget `Style` shadow | `shadow_tokens` | multi-layer `Elevation` (raised, floating, overlay, per control) |
| focus ring | theme `focus_ring_width`/`offset`, `color.focus_ring`, per node `FocusRing` | no separate ring? | per-widget (`Status::Focused` of a text input) | `ring` color | `border_focus` |
| motion | `motion.*` (none, ease, spring), `default_motion = none`; the system's reduced motion (portal `reduced-motion` or GNOME `enable-animations`, `ZELAZO_REDUCED_MOTION`) makes every motion jump | one `animation_time` | none in the theme | `MotionTokens` (durations, easings, springs) and `reduce_motion` | rune-motion with system reduced motion |
| widget variants and overrides | `ButtonKind` Primary/Secondary/Ghost/Danger; `FieldLook` for text fields; otherwise replace the node's `Style` | per widget (`Button::fill`), `ui.style_mut()` | `Catalog` + `.style(\|theme, status\|)` closures; button primary/secondary/success/warning/danger/text/background/subtle | widget properties (`primary`, `colorize-icon`) | `ButtonVariant` Default/Primary/Secondary/Danger/Info/Success/Warning/Ghost/Link/Text/Custom | variants in kit widgets |
| state styles | `-hover`/`-pressed`, `-selected` and `-disabled` color variants swapped by the scene (selected and disabled flow down to the descendants, `surface-selected-hover` chains); focus = ring; the checkbox and switch still pick their disabled colors in code | noninteractive/inactive/hovered/active/open + `disabled_alpha` | `Status` Active/Hovered/Pressed/Disabled (+Focused) per widget | hover/active per role | `hover`, `pressed`, `*_disabled` |
| high contrast, contrast checks | WCAG check of 10 pairs at load (`CONTRAST_PAIRS`, warning `LowContrast`); built-in `high_contrast` theme (white on black, yellow accent, every pair above 7:1) | none | `readable()` picks legible text when generating | none | OKLCH scales |
| theme from file, hot reload | TOML (`format`, `extends` a built-in theme or another file, `[light]` and `[dark]` in one file, `@color.x` aliases, validated, diagnostics with hints); protocol `set` with TOML or a path; `--theme brand.toml` and a window that loads it again when it or a file it extends changes (polled twice a second) | `Style` with the `serde` feature, no loader | `Palette` with `serde`, no loader | JSON `ThemeSet` (several light/dark themes per file), `ThemeRegistry::watch_dir` reloads on change (notify) | JSON embedded at build time |
| derived palettes | `color.x/NN` opacity; in a theme file `lighter(c, n)`, `darker(c, n)`, `mix(a, b, n)`, `hover(c)`, `pressed(c)`, `weaker(c)`, `stronger(c)` in OKLCH, and `shades = ["accent"]` derives a seed's `-hover`, `-pressed`, `_weak` and `_strong`; the bundled themes keep hand-made values | none | `Extended::generate` in OKLCH (darken, lighten, mix, `readable`) | `apply_semantic_config` derives tokens | OKLCH, 12-step scales per hue |
| scale and text size | display scale per window (`Harness::set_scale`, `--unscaled`) times an app zoom (Ctrl +, Ctrl -, Ctrl 0 in a window, 0.5 to 3 in browser steps, `window {zoom}`); no text-only scale | `set_zoom_factor`, Ctrl +/- (`zoom_with_keyboard`) | `scale_factor()` of the app | `font_size` in the theme | `Cx::zoom` |
| per-subtree theme | yes, colors only: `cx.themed(&theme, |cx| ...)` paints a subtree (or a window's whole view) in another theme's colors, shadows, scheme and focus ring, the window's sizes, type and motion kept | yes, per `Ui` | yes, `Themer` widget | no (globals) | no (global) | kit passed as a value |
| RTL | base direction per subtree (`ViewCx::directed`) or for the whole application (`Runtime::set_direction`, `ZELAZO_DIRECTION=rtl` to try one): text bidi by it, `Start` at the right, `row` reversed, columns started at the right, and with it most controls, menus, tabs, tables, trees, fields, calendars and range sliders with their arrow keys, the vertical scroll bar at the left (`TODO.md` lists those that are not: slider, progress bar, chart); the caret, hit-testing, a selection of several parts where the direction changes and the ellipsis follow right-to-left runs (never seen with a real RTL font, `TODO.md` Verify); no bidi cursor movement | no? | no? | no? | partial? |
| icon theming | SVG as a mask in the text color around it, or the `foreground` of its node (`SvgSource::new`, `.colors()` keeps file colors) | `Image::tint` | svg `Style` color? | icon color via text color? | `Glyphs` icon set in the kit |
| custom widgets with the theme | yes: same tokens; app tokens as constants (with a test that both themes define them) | read `ui.visuals()` | implement `Catalog` for the theme | read `cx.theme()` | read the kit |
| tests and screenshots per theme | theme is an axis of screen keys (`screen__state__theme`), `tools/visual/screens.json`, gallery swept in every theme, `monkey` and the explorer switch themes, `dark_tokens.json` snapshot | manual (kittest per theme) | manual | manual | manual |


What zelazo's theming is missing, by usefulness for a desktop app and a touch application:

1. A per-widget size (gpui-component's `Size` xs/sm/md/lg): the stock control heights, paddings, mark and switch sizes, table and tree rows are `space.*` tokens (a touch theme sets 48 px targets), and only a table and a tree take their own row height.
2. The OS dark/light setting on Linux needs the `system-preferences` feature of `zelazo-shell` (zbus, off by default like `accessibility`); winit does not report it there, and without the feature `--theme system` stays on the dark theme. Following it is there: `Task::follow_system_theme(light, dark)`, `--theme system`, winit `ThemeChanged` on Windows and macOS, the portal's `color-scheme` on Linux.
3. Container colors (a weaker fill of each role for a banner or a chip, as Material's `*_container`); `secondary`, `info`, the `on_` text color of every role and `ButtonKind::Danger` are there.
4. A `-focused` color variant (focus is only the ring), and the disabled marks of the checkbox and switch, still picked in widget code; `-disabled` and `-selected` variants are there.
5. The OS accent color as a seed (egui): `ViewCx::system_accent` gives the portal's `accent-color` (Linux, `system-preferences`), the DWM accent of Windows (`reg query`) or the `AppleAccentColor` of macOS (`defaults`), the last two read once at start, `Theme::with_accent(color)` derives the hover, pressed, `on_accent`, focus ring and selection colors from a seed (an application applies the OS accent with it); `Task::set_theme_choice(ThemeChoice::system(light, dark).following_accent())` makes the theme follow the OS accent (and its changes) by itself. Colors derived from a seed in OKLCH are there (`shades`, `lighter`, `mix`, ...).
6. A subtree theme with its own sizes and type: `ViewCx::themed` takes only colors and the look of the theme, because layout, text measuring and carets read the window's theme.
7. Smaller: a border width token, more than one shadow layer per elevation.

## 12. Feature matrix by area

What zelazo has next to the toolkits that were checked in this repository. A cell is `yes`, `partial (what is missing)`, `no` or `?` (not checked here); the evidence of each row is the spike notes named in the last column, the generated performance tables, or zelazo's code and tests. Slint is mostly `?` because its spike only builds the `idle` and `ui` scenarios. The features of zelazo that were not compared with anything are listed in 12.2.

### 12.1. Compared

| feature | zelazo | egui | iced | gpui | Rune | evidence |
| --- | --- | --- | --- | --- | --- | --- |
| renderers | CPU reference (vello_cpu), wgpu, glow (OpenGL ES 2.0 and 3.0, GL 3.3); the GPU output is verified against the CPU | wgpu and glow; CPU only through a third-party rasterizer | wgpu, tiny-skia | wgpu only | wgpu only | `REPORT.md` of each spike, `PERFORMANCE_ANALYSIS.md` section 6 |
| idle draws nothing | yes, 0 frames | yes (9 frames in 10 s in `spikes/results-gpu`), but a focused `TextEdit` blinks and keeps repainting | yes (3 frames, then nothing) | yes (2 frames in 10 s) | yes (one frame, no caret blink) | `idle` rows of `DIFFERENCES_PERFORMANCE.md`, `REPORT.md` |
| incremental frame (only changed nodes are laid out and drawn) | yes, checked against a from-scratch frame (`E-APP-005`) | no | partial (the widget tree is diffed; the view is rebuilt per message) | no (whole window on any change) | `?` (an `Unchanged` frame is detected) | `REPORT.md`, `ui_spot_*` and `card_spot_*` rows |
| damage regions, partial present | yes (CPU and GPU) | no | tiny-skia only, and scrolling repaints nearly all | no | no mention | `REPORT.md`; `PERFORMANCE_ANALYSIS.md` for the software renderers of Slint and iced |
| same pixels on x86_64 and aarch64 | yes (CPU renderer) | no (kittest snapshots depend on the rasterizer) | `?` | `?` | `?` (0 of 480 000 pixels differ between two renders on one machine) | `docs/results/VELLO_CPU_SPIKE.md`, `REPORT.md` |
| video, many streams | yes (RGBA, NV12, I420, DMA-BUF planes) | partial (a texture per stream; `TextureHandle::set` allocates per update, 4 x 4k30 does not hold) | partial (the `shader` widget works; `image::Handle` leaks) | partial (BGRA copy per frame, 4 x 4k30 does not keep up) | partial (NV12 modelled, no zero-copy import on Linux) | `video_*` rows, `REPORT.md` |
| large data | yes (1M-row virtual list, 5 MB editor) | partial (1M-row table at 60 fps; stock `TextEdit` 5 MB: slow typing, 1.2 GiB) | partial (no stock virtualization; own list and editor took 200-380 lines) | yes (cheap virtualization of a list and an editor) | partial (1M rows ok; 5 MB editor: String, 4.7 s per key) | `list_1m`, `editor_5mb`, `REPORT.md` |
| work off the UI thread, and taking it back | yes: `Task::run`, `Task::stream`; `Task::named` drops the late answer of the older task of a name, `Task::cancel` cancels it, a stream learns that it was (`Sender::is_cancelled`) | no tasks of its own: a thread of the application and `request_repaint` | yes: `Task::abortable` gives a `Handle` to keep, `abort_on_drop` | yes: dropping the `Task` cancels it | `?` | tests `crates/zelazo-app/tests/named_tasks.rs`; `iced_runtime-0.14.0/src/task.rs:231`, `gpui-pre-scheduler-0.3.14/src/executor.rs:437`; no `spawn` in the sources of egui and eframe 0.37.0 |
| frame diagnostics (time per stage, GPU time, overlay) | yes (`window` in the protocol, F12 overlay, GPU time through timestamp queries) | no (debug options only in debug builds) | no public counters; the overlay is an external tool | a profiler, an overlay and an inspector in the core; no draw-call or GPU counters | frame, commit and interaction instrumentation | `DEBUG.md` and `REPORT.md` of each spike |
| headless tests and AI control | yes (tree, screenshots, key and index control, explorer, scenarios; the user points at a node for the agent) | yes (kittest, `egui_mcp`) | yes (`iced_test`) | yes (queries by id, role, label, value) | yes (`--snap`, `--tree`, `--script`) | section 7.1 |
| hot reload | yes (theme and node properties live, subsecond patching, rebuild with replay) | yes (subsecond, about 1 s; a struct layout change corrupts memory silently) | failed in the spike; marked experimental | yes (about 1.7 s, keeps state; breaks on a struct layout change) | yes (about 1.0-1.2 s, state kept) | `LIVE.md` of each spike |
| accessibility | AccessKit, off by default | AccessKit | none stock | AccessKit | AccessKit | `WIDGETS.md` |

### 12.2. Features of zelazo (not compared)

#### Layout and drawing

| feature | zelazo |
| --- | --- |
| flex, block, grid; scrolling in f64; aspect ratio; layers; kept in window, fixed, anchored boxes | yes (taffy) |
| pixel-exact layout | yes |
| transforms (translate, scale, rotate), opacity, enter transforms, clip along round corners | yes |
| gradients (linear, radial, conic), shadows, background blur, dashed and open borders, per-corner radii | yes |
| transitions of colors, opacity and transforms without a view rebuild (ease, spring), reduced motion | yes |
| lines, polygons, arcs, charts (line, bar, area) | yes |
| SVG and raster images (PNG, JPEG, TIFF), tinting, mipmaps, pixelated sampling | yes |

#### Text

| feature | zelazo |
| --- | --- |
| rich text (bold, italic, code, links in one paragraph) | yes (`rich_text`: one shaped text with faces, sizes, colors, boxes and lines of its parts, links that Tab stops at; `selectable_text`: the same with selection and copying) |
| shaping, wrapping, bidi, right-to-left areas | yes (parley, harfrust) |
| ellipsis, line limit, clipping, ink drawn past the box | yes |
| variable fonts, italic, system font fallback (CJK, symbols), own fonts | yes |
| glyphs in color (emoji of the system's fonts: `COLR` 0 and 1, `CBDT`, `sbix`), the same on the CPU, wgpu and OpenGL | yes (no emoji font is bundled; tried with small test fonts, not with a whole Segoe UI Emoji or Apple Color Emoji) |
| text field and text area: selection (Tab into a field selects its text), undo and redo, password (never copied, a screen reader gets only its length), invalid state, read only, a limit of characters | yes (IME only tested with synthetic input) |
| text field with a prefix, a suffix, icons or buttons in its box, a button that empties it (`input_group`); text at the left, in the middle or at the right | yes (a text area only at the left) |
| hinted glyphs and advances on whole pixels per theme, to match another toolkit | yes |

#### Input and interaction

| feature | zelazo |
| --- | --- |
| focus: ring only from the keyboard, trapped in a modal, going round in an open menu or popover, forwarding, focus on show, reveal focused node, Tab goes on from where the focus was lost or the page was pressed, a search field that takes letters typed anywhere, Enter in a field pressing the default button | yes |
| shortcuts, key releases, hold, press outside, pointer up wherever it ends | yes |
| touch: kinetic scrolling, pages by drag, drag-to-set value, pinch, long press; a swipe across a slider scrolls the page (as GTK 4.22.5, `gtkscrolledwindow.c`; `drag_across.rs` in `crates/zelazo-test/tests/all/`) | yes |
| keys nothing else wants scroll the box around the focus, or the largest one (arrows, page keys, Home, End; `scroll_keys.rs`, same place) | yes |
| wheel: the box that scrolls keeps the wheel while it turns, Shift turns it sideways (`wheel_hold.rs`, same place) | yes |
| on-screen keyboard of the application, page that pans for the keyboard | yes |
| files dropped in; internal drag and drop; rubber-band selection; files dragged out | partial (files out only on X11, `Task::start_file_drag`) |
| clipboard: text, files, content in several formats at once (a picture, HTML with its text; every format on Linux only); the primary selection of X11 and Wayland (selected text pasted by a middle click); native file chooser | yes (through the `Platform` trait and `Task`; `zenity`, `kdialog`, with the `file-portal` feature the desktop portal; on Windows the common dialogs through `powershell.exe`) |
| a link that opens the system's browser or mail program (`hyperlink`, `Task::open_url`: only `http`, `https`, `mailto`) | yes |
| multiple windows, undocking a panel into its own window | yes |
| the window at run time: size, place, maximized, full screen, above the others, to the front, a mark in the taskbar (`Task::window`) | yes (Wayland allows only size, maximized and full screen) |
| a question before the window closes (`App::close_requested`) | yes |
| the icon (from an SVG or an `.ico`), manifest and version information inside the Windows executable, the same icon in the title bar and the taskbar | yes (`zelazo-build`, without `rc.exe` or `windres`) |
| an icon in the tray with a menu, the window hidden there instead of closed (`App::tray`) | yes (`tray` feature, off by default) |
| progress and a count on the button of the taskbar (`Task::window`) | partial (only Windows) |
| notifications and system sounds (`Task::notify`, `Task::play_sound`) | partial (not on macOS) |
| one running instance | no (open decision 92) |
| the size and place of the window for the next start (`WindowPlacement` of `App::on_close`), left out when its monitor is gone | yes (no place on Wayland) |
| accessibility (AccessKit): roles, names, states, actions, which item of how many and the one the keys are at, per window; off at run time | yes (`accessibility` feature, off by default) |

#### Themes, translations, tooling

| feature | zelazo |
| --- | --- |
| theme tokens, built-in light, dark, neon and high contrast, theme files that extend one another, derived colors, following the system's dark mode, text scale, app zoom | yes |
| translations (Fluent, pseudolocalization), the language of the system at the first start | yes |
| hot reload: theme and node properties live, subsecond patching, rebuild with replay | yes |
| headless screenshots, tree dump, control by key or index, JSON-RPC and MCP | yes |
| record and replay of messages, random input, UI explorer, mock services, parallel end-to-end scenarios | yes |
| screen comparison: reference screenshots, tree diff, frame colors, animation tapes, data_storer | yes |
| checks of a screen for use: text cut off or wholly out of reach, broken inside its words, over other text or shortened with no tooltip, controls out of reach, covered or without a size, popups larger than the window, boxes that cannot scroll, long lists built whole, contrast of the text as drawn, size of touch targets, work hidden under a sheet, pictures decoded far larger than drawn (`Harness::design_lints`, `--lint`, `lints` in the protocol, outlines in the window with F12; `Explore::design` looks after every step of the explorer; `--fit` and `Harness::unfit` try the same screen with larger text, in smaller windows and with longer texts) | yes |
| a frame saved as a file (display list and pictures) and drawn again without its application: compared between the renderers whole, in parts and moved, cut down to the commands a fault needs, timed (`just replay`; the idea is GTK's `gtk4-rendernode-tool` and `testsuite/gsk/compare-render.c`) | yes |
| films from a script: variants side by side, captions, MP4 (`--film`) | yes |

#### Platforms

| platform | zelazo |
| --- | --- |
| Linux x86_64 and aarch64 (X11, Wayland) | yes (real window tests under Xvfb and Weston, qemu aarch64) |
| Windows 10 and 11 (MSVC) | yes (CI with tests on WARP; a real window test on the desktop with DirectX 12, Vulkan, GL, WARP and the CPU: Unicode, AltGr and dead keys, the clipboard, wheel, a dragged border, minimize, maximize, monitors at 100% and 150% with the window moved and dragged between them, the file chooser; glow draws through WGL when asked to, not yet run on a real Windows) |
| Linux console without a compositor (DRM/KMS, framebuffer) | partial (`zelazo-kms`: the CPU renderer on `/dev/fb0`, turned as weston's `transform`, libinput; one buffer, no control protocol, its DRM/KMS output not run on hardware yet) |
| macOS | no (unverified; no OpenGL context there, only wgpu and the CPU renderer) |
| web (wasm32 in a browser page) | partial (wgpu on WebGPU, else WebGL 2, or the CPU renderer into a canvas (`?renderer=cpu`) through winit and softbuffer: mouse, touch, wheel, keyboard, composition and soft keyboard text, clipboard, resize, scale; no file dialogs, the control protocol only as `window.zelazoRequest`; `just web-test` in headless Chromium) |
| mobile, microcontrollers | partial (Android through the gallery APK on an emulator, no iOS, no microcontrollers) |

---

## Rendering: egui 0.37 (eframe, glow) and zelazo, side by side

A reference for comparing how egui and zelazo turn application state into pixels, group by group, so the strengths and weaknesses of each technique can be checked without re-reading both code bases. Every group has the same sub-headings on both sides: what it does, where (file:line), cost per frame, strengths, weaknesses on weak GPUs (Vivante GC2000, GLES2), and knobs. egui paths are relative to `~/.cargo/registry/src/index.crates.io-*/`; zelazo paths are relative to this repository and carry no line numbers (search by name). The egui file:line references are valid for 0.37.0 only.

### Overview

#### egui

Source-grounded cheat sheet. Paths are relative to `~/.cargo/registry/src/index.crates.io-*/`; `egui-0.37.0/src/context.rs:2128` means that crate, that file, that line. Facts are from the sources unless marked "guess".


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

Paths are relative to the repo root and give no line numbers: search by name. The description is of the current tree.

One-paragraph map: `App::view(&ViewCx) -> Element<Msg>` is rebuilt eagerly after every message (`crates/zelazo-app/src/runtime.rs`) into an IR `Node` tree plus a handler map. When the window draws, `Harness::render_frame` (`crates/zelazo-test/src/render.rs`) lays the tree out with taffy and a between-frames `LayoutMemory`, builds a `DisplayList` of `Arc<Command>` with `SceneMemory` (unchanged nodes keep their `Arc`), scales it, lets the `Animator` recolor/turn it, diffs it against the previous list into damage rectangles, and hands an `Arc<DisplayList>` plus a media snapshot to the render thread. There the glow (or wgpu) renderer turns commands into 80-byte quads (`Instance`), keeps quads of commands whose `Arc` did not change, uploads changed ranges, cuts the quads into runs of one shader class and texture (one draw call each), draws them into a persistent frame texture (only the damaged regions, scissored), then copies the damaged part of that texture to the window back buffer and swaps with damage. The CPU path (tiny-skia) repaints the damaged regions of a kept frame instead.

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
- `request_repaint()` = 2 frames. A 30 fps source that calls it per frame costs 60 frames/s)`, it paints once).
- Stock `Spinner` calls `ui.request_repaint()` every frame (`egui-0.37.0/src/widgets/spinner.rs:40`), animated `ProgressBar` too (`widgets/progress_bar.rs:132`): the whole window runs at display rate while visible.
- Cursor motion repaints the whole window; on a touch panel only real touches matter, but a stray hover/mouse device costs full frames.

**Knobs**: `ctx.request_repaint_after(d)` / `request_repaint_after_secs`; `request_repaint_of(viewport)`; `NativeOptions::glow_options.vsync` (ignored on Wayland); `Options::repaint_on_widget_change` (default `false`, compares widget rects and repaints on change, `context.rs:3212-3218`); `NativeOptions::run_and_return`.

#### zelazo

**What it does**
- winit 0.30 event loop, `ControlFlow::Wait` when idle: zero frames, zero CPU (`crates/zelazo-shell/src/window.rs`). The only wake-ups without input are: the next app timer (`Task::after`), a held press repeating, a `ViewCx::hovered_for` deadline, the next animation step, caret blink; they become `ControlFlow::WaitUntil` (`window.rs`, `crates/zelazo-shell/src/session.rs`).
- After every input, task result, protocol request or frame report the handler calls `request_frame_if_needed` (`window.rs`): `request_redraw()` only if `Session::needs_frame()` (`session.rs`: pending wheel, `Harness::needs_frame` = dirty / no frame yet / undelivered damage / animation due, `crates/zelazo-test/src/harness.rs`, or new video frames) and no frame is in flight.
- On `RedrawRequested` (`window.rs`) `frame::build` (`crates/zelazo-shell/src/frame.rs`) runs the whole pipeline on the window thread (`Session::scene` -> `Harness::take_damage` -> `ensure_frame` -> `render_frame`) and returns `None` when nothing changed and the window is not stale (no frame presented). Otherwise the `Frame` (Arc list, media snapshot, damage, overlay) goes to the painter.
- Render thread `zelazo-render` (`crates/zelazo-shell/src/render.rs`): at most one frame in flight; its report comes back as `ShellEvent::Frame`, and only then is the next frame requested (`window.rs`, `crates/zelazo-shell/src/window/paint.rs`). Timers are held while a frame is owed (`Runtime::hold_timers`, `window.rs`) so a slow view cannot starve drawing.
- Vsync: glow leaves EGL its default swap interval (normally 1) and sets 1 under WGL (`crates/zelazo-gpu/src/gl/context/`, `pace`); wgpu uses `surface.get_default_config` (`crates/zelazo-shell/src/wgpu_painter.rs`, FIFO by default). The swap blocks the render thread, not the window thread.
- Input coalescing: wheel deltas are summed per pointer position and applied once before the next frame or input (`session.rs`); pointer moves that stay over the same hovered node do nothing unless the view read the pointer (`session.rs`).
- How many frames a click costs: press -> `update` + view rebuild + frame (pressed look); release -> `update` + rebuild + frame. So 2 frames minimum, plus 16 ms frames of colour transitions for nodes with a `motion` style (`crates/zelazo-scene/src/animate.rs`), plus a hover frame if the pointer entered a node.

**Where** `crates/zelazo-shell/src/window.rs`, `window/paint.rs`, `render.rs`, `frame.rs`, `session.rs`; `crates/zelazo-test/src/harness.rs`.

**Cost per frame** Fixed per-frame bookkeeping on the window thread is O(commands) even when little changed (see G10). Event handling itself is cheap; the view rebuild happens at message time, not at frame time.

**Strengths** True idle (no polling, no repaint loop); one frame in flight keeps latency at one frame; frame production overlaps with the previous swap thanks to the render thread; timers cannot starve frames; wheel bursts collapse into one frame.

**Weaknesses / pitfalls on weak GPUs** The pipeline up to the display list runs on the window thread, so view+layout+scene time adds directly to input latency; the render thread only overlaps GPU submission and swap. Eager rebuild per message means N messages between two frames cost N view builds (task results of one pump are batched, `runtime.rs`, events are not). No frame pacing or "skip if late" logic: zelazo renders as many frames as the swap allows (33 fps vs egui 29 fps on the list scroll), which is why total CPU is higher even at per-frame parity (1.90 vs 1.89 % CPU per frame).

**Knobs** `WindowOptions::single_thread` / `ZELAZO_RENDER_THREAD=0` (paint on the window thread, `window.rs`); `WindowOptions::frozen_clock` / `ZELAZO_CLOCK=frozen`; `caret_blink: CaretBlink::Steady` / `ZELAZO_CARET_BLINK=0` (no blink wake-ups); no knob for swap interval or a frame-rate cap (none; the spin `steps` and the 16 ms animator step are the only rate limiters).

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

**Cost per frame**: all app code + widget code for everything the app chooses to show (O(widgets shown)); a hash per widget id; shape construction for everything painted (culling only happens later in the tessellator).

**Strengths**: no retained tree to keep in sync; trivially consistent with app state; screen transitions are instant because nothing is loaded or compiled.

**Weaknesses / pitfalls on weak GPUs**: work scales with what is built, not with what changed; a list that builds all rows costs all rows every frame (see G11); AccessKit tree per frame is CPU cost on a Cortex-A9`).

**Knobs**: `Options::max_passes`, `warn_on_id_clash`, `Id::unique`/`with`, `ui.is_rect_visible(rect)` to skip building invisible parts (`ui.rs:693`), `ctx.enable_accesskit()`, eframe feature `accesskit`.

#### zelazo

**What it does**
- Retained-tree, Elm-style: `App::update(msg) -> Task`, `App::view(&ViewCx) -> Element<Msg>` (`crates/zelazo-app/src/runtime.rs`). `Runtime::apply` = `update` then `rebuild` immediately (`runtime.rs`). `build_views` (`runtime.rs`) loops up to 3 times when a view's scroll request moved an offset.
- `ViewCx::with_ui` (`crates/zelazo-app/src/cx.rs`) clones the UI store maps (scroll offsets, scroll requests, carets) into fresh `Arc`s for every build and resets the "what did the view read" flags; reads are tracked (`pointer_over`, `is_hovered`, `scroll`, `viewport`, `size`, focus/caret) so only views that read something are rebuilt when it changes (`cx.rs`, `Runtime::sync_view` `runtime.rs`).
- `Element::build` (`crates/zelazo-app/src/element.rs`) splits into `Node` (IR) and `Handlers` (`FxHashMap<(NodeKey, EventKind), Handler>`, `crates/zelazo-app/src/handlers.rs`).
- Identity: every node has a `NodeKey` (inline up to 22 bytes, else `Arc<str>`, `crates/zelazo-ir/src/key.rs`); keys identify nodes for layout memory (by pre-order index + key hash), scene memory, diff (key + part), animator, hit tests, protocol and AccessKit.
- `ViewCx::memo(key, deps, build)` (`crates/zelazo-app/src/memo.rs`): a subtree built from the same `deps` hash (SipHash) is moved out of the previous tree by child-index path, with its handlers (`memo.rs`); the memo marks produce `TreeChanges::Nodes` (`memo.rs`). Without memos (or when the node count changed) the runtime reports `TreeChanges::All` and later stages compare digests themselves.
- The previous tree is dropped on a `zelazo-discard` thread (queue of 2) because freeing thousands of nodes cost ~10% of a frame (`memo.rs`).
- State storage: app state in the `App`; widget/UI state (`UiStore`: scroll offsets, focus, carets, hover, pressed, IME composition) in the runtime (`crates/zelazo-app/src/ui.rs`).

**Where** `crates/zelazo-app/src/{runtime.rs,cx.rs,element.rs,memo.rs,handlers.rs,ui.rs}`.

**Cost per frame** A frame without messages builds no view. A message rebuilds the whole view (allocating every `Node`, `String` text, `Style`, handler closure) unless subtrees are memoized.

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

**Weaknesses / pitfalls**: no flex/grid solver; centering or sizing by content needs the previous frame or a discard pass (one-frame jitter or double CPU cost);

**Knobs**: `Options::max_passes`; `UiBuilder::sizing_pass()`; `Ui::is_sizing_pass()`; `ctx.will_discard()`.

#### zelazo

**What it does**
- taffy 0.17 (flex, block, grid) run on zelazo's own tree type (`crates/zelazo-layout/src/tree.rs`), f64 edge rounding and scroll offsets applied at placement (`layout_window_scrolled`, `crates/zelazo-layout/src/engine.rs`).
- `layout_frame` (`engine.rs`): flatten to pre-order (`memory.flatten`, skipping reads of unchanged childless nodes, `crates/zelazo-layout/src/remember.rs`), `find_changes` (`crates/zelazo-layout/src/changes.rs`: per marked node a `Content {key hash, Node::digest, children}`; equal shape -> `Nodes(marks)`, different count -> `Spliced` run by key prefix/suffix, else `All`), `solve` (`remember.rs`), `place` -> `assemble` (`crates/zelazo-layout/src/assemble.rs`).
- `solve`: reuse kept taffy tree when epoch (theme revision, text engine id, fonts revision, `crates/zelazo-test/src/render.rs`) and viewport are the same; `update` (`remember.rs`) sets styles of changed nodes and marks dirty only leaves whose measured answer can differ: `MeasureKey::Text(hash of text+typography+overflow)`, `MeasureKey::Always` for other measured leaves unless `Measure::answers_from_the_node()` (`crates/zelazo-layout/src/measure.rs`, true for `TextMeasure` and `EstimateMeasure`); a changed leaf is re-asked its previous questions (`tree.answers_as_before`) and stays clean when the answers match ("same room").
- Settled leaves (box size known from a definite size or px style) are asked `Measure::measure_settled` (`engine.rs`, `measure.rs`): text answers box width + line height without shaping (commit 0b57297: list first-frame layout 99 -> 29 ms).
- `assemble::place_touched` (`assemble.rs`) places again only nodes that moved, were marked, have a scroll range, or whose parent handed down a change (clip, layer, context, path); paint order / key index / scrolling lists are rebuilt only when needed and shared via `Arc`.
- Multi-pass: up to `VIEWPORT_ROUNDS = 3` relayouts when the view reads `viewport`/`size` (`crates/zelazo-test/src/render.rs`) and up to `REVEAL_ROUNDS` for focus reveal scrolling (`render.rs`).

**Where** `crates/zelazo-layout/src/{engine,remember,changes,assemble,place,answers,tree,measure}.rs`; driven from `crates/zelazo-test/src/render.rs`.

**Cost per frame** No change: flatten O(nodes) + `find_changes` early-out (`changes.rs`). Changed text: digest of marked nodes, taffy re-solve of the dirty spine. Scroll: no solve, but every descendant of the scrolled node is placed again (O(rows): `place_touched` ~650k Ir/frame for ~400 rows). Spinner after 75a5310: layout 279M -> 143M Ir over 882 frames (host callgrind).

**Strengths** Real incremental layout with exact change detection; answer memoization stops dirty propagation for leaves whose size did not change; settled-leaf shortcut; f64 placement exact for huge scroll ranges.

**Weaknesses / pitfalls** Scrolling a non-virtual container re-places all its descendants every frame (and then repaints all of them in the scene, G10/G11). `Layout` keeps `Arc<NodePath>` per node and an `FxHashMap<NodeKey, usize>`; first frames are allocation heavy (list first frame layout 29 ms on i.MX6 after the fix). Viewport-reading views can cost up to 3 layouts per frame.

**Knobs** `ZELAZO_LAYOUT_MEMORY=0` (layout and scene from scratch each frame, `render.rs`); `Measure::answers_from_the_node` for custom measures; px sizes on leaves to hit the settled path; `Raster::Checked` (tests) also lays out from scratch and compares (`render.rs`).

### G4 Text

**Comparison:** Both shape and rasterize with skrifa-based stacks and cache laid out text. egui caches galleys with ready meshes and drops the whole atlas above 80%; zelazo has an R8 atlas that grows from 512 to 4096 pixels a side (4x smaller per glyph than egui RGBA) and two-generation caches. zelazo wins on memory; egui is cheaper once text is laid out because its galley already is geometry.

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
- Warm-up:
- `vello_cpu` context, resources and pixmap are allocated per glyph (`font_face.rs:155-160`).
- RGBA8 atlas as wide as `GL_MAX_TEXTURE_SIZE`: every height doubling re-uploads `width x height x 4` bytes with `glTexImage2D` and clones the whole image on the CPU (`texture_atlas.rs:209`). Guess: GC2000 reports 8192, so a 256-row atlas is 8 MiB on the CPU plus 8 MiB on the GPU.
- The 80% clear causes a re-rasterization storm of everything on screen in one frame.

**Knobs**: `Visuals::text_options` (`font_hinting`, `subpixel_binning`, `color_transfer_function`); `FontDefinitions` / `ctx.set_fonts` / `add_font`; `FontTweak::hinting`; `NativeOptions::system_font_fallback`; eframe features `default_fonts`, `system_fonts`; `TessellationOptions::round_text_to_pixels`; `ctx.fonts(|f| f.layout_no_wrap(..))` to measure. Warm-up API: none.

#### zelazo

**What it does**
- Fonts: bundled fonts (`crates/zelazo-text/src/fonts.rs`, shared `Blob`s, `engine.rs`), app fonts via `add_font`, system fonts through fontique/fontconfig dlopen only in a window and by default only when a frame first has a missing glyph (`Harness::system_fonts_when_missing`, `crates/zelazo-shell/src/window.rs`; the render frame is redone after loading, `crates/zelazo-test/src/render.rs`).
- Shaping and line breaking: Parley 0.13 (`crates/zelazo-text/src/engine.rs`); whole-pixel advances option (`TextAdvances::Pixel`, `crates/zelazo-text/src/pixel.rs`).
- Caches (`crates/zelazo-text/src/cache.rs`): two-generation `TextCache` keyed by (style key, text) with borrowed-text lookups; a "turn" (drop the old generation) at `end_frame` after 8192 new entries (`cache.rs`), or at `CACHE_LIMIT = 65536` without frames (`engine.rs`). Separate caches: `shaped` (StyleKey, width), `widths`, `carets`, `placed` (StyleKey, box w/h bits, placement bits), `elided` (`engine.rs`). `StyleKey` = family, size bits, weight, line height, letter spacing, italic, advances (`engine.rs`; a named family clones its `String` per lookup).
- One engine behind a `Mutex` (`SharedText(Arc<Mutex<TextEngine>>)`, `crates/zelazo-text/src/measure.rs`), shared by the view (carets), layout (measure), the missing-glyph check and the GPU renderer on the render thread (`shape_placed` per changed text command, `crates/zelazo-gpu/src/scene/instances/mod.rs`).
- Glyph rasterization: skrifa outlines (hinting per `TextRaster::hinting`, hinting instances shared per face/size) -> vello_cpu path fill with anti-aliasing -> coverage curve applied (`crates/zelazo-gpu/src/scene/atlas.rs`); the same rasterizer as the CPU renderer so edges match.
- Subpixel positioning: `GLYPH_STEPS = (4, 1)`: quarter pixels across, whole pixels down (`crates/zelazo-text/src/outline.rs`); the glyph quad itself lands on whole pixels (`instances/mod.rs`), so glyph quads qualify for the fast shader class.
- Atlas: one single-channel texture that starts at 512x512, 256 KiB, and doubles while a frame does not fit, up to 4096x4096 or the device's limit (`FIRST_ATLAS_SIDE`, `MAX_ATLAS_SIDE`, `crates/zelazo-gpu/src/scene/mod.rs`; `LUMINANCE` on GLES2, `R8` on GLES3/GL, `crates/zelazo-gpu/src/gl/mod.rs`), NEAREST sampling (`crates/zelazo-gpu/src/gl/scene.rs`). Shelf packer of `etagere` with 1 px padding (`atlas.rs`), `FxHashMap<GlyphKey, Placed>` (key: face id, face index, glyph id, size bits, step_x, step_y, raster). When full, the glyphs the frame does not draw make room; then the atlas grows, and only at its largest it is emptied and the frame rebuilt; on the next failure glyphs are dropped for that frame (`gl/scene.rs`, `atlas.rs`). A glyph in color takes four planes of it (red and green over blue and alpha). A glyph wider or taller than 512 px (`BIG_GLYPH`), or 256 px in color, stays out of it. Each new glyph is one `glTexSubImage2D` (`gl/scene.rs`).
- Missing glyph check every frame (`crates/zelazo-raster-cpu/src/glyphs.rs`): every text command not shared by `Arc` with the last list and whose hash is not in the "complete" set is shaped again and checked for `.notdef` (diagnostic `W-RENDER-004`) and for glyphs in color too large to draw (`W-RENDER-002`).

**Where** `crates/zelazo-text/src/{engine,cache,measure,outline,pixel,shaped}.rs`, `crates/zelazo-gpu/src/scene/atlas.rs`, `crates/zelazo-raster-cpu/src/glyphs.rs`.

**Cost per frame** Unchanged text: nothing on the GPU side (quads kept). A text command whose `Arc` changed (moved row, recolor): `shape_placed` cache lookup under the global mutex, per glyph an atlas hash lookup, plus a `GlyphCheck` hash-set lookup/insert on the window thread. New glyph variants: outline + tiny-skia fill + one texture upload each.

**Strengths** Pixel-identical text between CPU and GPU; two-generation cache keeps steady-state frames allocation-free; borrowed lookups; lazy system fonts (first frame 483 -> 401 ms with the portal fix).

**Weaknesses / pitfalls** Global text mutex shared by window and render threads (contention possible while the render thread rebuilds many text quads); `placed` cache key includes box size, so a resize reshapes everything; the atlas is emptied when it overflows at its largest size; 4x horizontal variants multiply atlas entries; per-glyph upload calls; the missing-glyph check reshapes every moved text command in a scroll (its set is keyed by command hash, which includes the rect) and is pure diagnostics overhead in production.

**Knobs** `WindowOptions::bundled_fonts_only` / `ZELAZO_SYSTEM_FONTS=0`; `system_fonts_at_start` / `ZELAZO_SYSTEM_FONTS=1`; theme `text_hinting`, `text_coverage`, `text_advances` (`TextRaster`, `TextAdvances`); no knob for the size of the atlas.

### G5 Shapes to GPU geometry

**Comparison:** egui tessellates on the CPU every frame with 1 px feathering (cheap pixels, CPU work per shape). zelazo sends one quad per shape and computes coverage per pixel (little CPU, more GPU per pixel). On Vivante the fast class closes most of the gap, and a large rounded, stroked or blurred box runs its own program only along its edges.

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

**Cost per frame**: CPU O(number of shapes x path points) for the whole screen, every frame; allocations for every output `Mesh`.

**Strengths**: one tiny shader for everything; any shape works on GLES2; AA independent of MSAA; pixel snapping makes rect UIs crisp.

**Weaknesses / pitfalls**
- Nothing is cached between frames; a static screen is re-tessellated on every repaint.
- Feathering AA is approximate (1 px ramp), shadows are linear ramps;
- Every shape is blended (transparent feather ring), no opaque fast path.

**Knobs**: `ctx.options_mut(|o| o.tessellation_options = ..)`: `feathering`, `feathering_size_in_pixels`, `coarse_tessellation_culling`, `prerasterized_discs`, `round_text_to_pixels`, `round_line_segments_to_pixels`, `round_rects_to_pixels`, `bezier_tolerance`, `parallel_tessellation`, `validate_meshes`, `debug_paint_clip_rects`, `debug_paint_text_rects`, `debug_ignore_clip_rects` (`tessellator.rs:666-754`); `RectShape::round_to_pixels`; epaint feature `rayon`.

#### zelazo

**What it does**
- No tessellation for boxes: every command becomes one or more axis-aligned quads (`Instance`), the fragment shader computes analytic coverage (`crates/zelazo-gpu/src/scene/instances/mod.rs`).
- `Instance` = 5 x vec4 f32 = 80 bytes: `bounds` (pixels covered), `shape` (box of the distance field, or atlas corner), `clip` (l,t,r,b), `color` (premultiplied), `params` (radius / stroke width / blur sigma, kind, square-corner bits, packed extras) (`instances/mod.rs`). Kinds: FILL 0, STROKE 1, SHADOW 2, GLYPH 3, MEDIA 4, SEGMENT 5, TRIANGLE 6, GRADIENT 7 (`instances/mod.rs`).
- Fill/stroke: rounded-box SDF, coverage `clamp(0.5 - d)` (analytic AA, a 1 px ramp) on straight edges and the area under the arc in eight columns on a corner pixel, stroke = outer minus inner box (`crates/zelazo-gpu/src/gl/scene.frag:35-62, 225-241`); per-corner square bits.
- Shadow: one quad over the blurred extent, Gaussian approximated by 8 samples of an erf-based row integral (`scene.frag:64-97`); CPU uses an integer box blur (`crates/zelazo-raster-cpu/src/shadow.rs`).
- A fill with round corners, a border or a shadow with at least 10 000 pixels of one color (or of nothing) inside is drawn in parts: a ring of up to four quads with the program of its kind, and a plain quad within, none for a border (`crates/zelazo-gpu/src/scene/instances/parts.rs`).
- Gradient: one quad per pair of neighbouring stops, colours and angle packed into float params, unpremultiplied interpolation like vello_cpu (`instances/mod.rs`, `scene.frag:186-215`).
- Polyline: one capsule quad per segment (axis-aligned bounding quad of the capsule), coverage from the distance to the segment with egui-like feathering; a line thinner than 1 px is 1 px wide with its width as opacity; a segment adds at a joint only what lifts it to the larger coverage of it and the segment before, as the reference takes the larger (`crates/zelazo-gpu/src/scene/shapes.rs`, `scene.frag:140-169`, `crates/zelazo-scene/src/stroke.rs`).
- Polygon: ear clipping on the CPU once per command hash, cached in `PolygonCache` (dropped when unused for a frame), diagonals that pass close to a corner turned the other way (`scene/triangles.rs`); one quad per triangle with edge coverage only on outline edges, each carrying the polygon's own two edges at its corners, so a corner parted between triangles is covered as a whole (`triangle_coverage` in `scene.frag`).
- Text: one quad per visible glyph (G4); decoration bars as FILL quads.
- CPU side computes only quads; all coverage math is per pixel on the GPU.

**Where** `crates/zelazo-gpu/src/scene/instances/mod.rs`, `scene/shapes.rs`, `gl/scene.frag`, `gl/fast.*`, `scene/shader.wgsl`.

**Cost per frame** CPU: O(changed commands) to build quads (kept quads reused, G10). GPU: every covered pixel of every quad runs the class's shader; capsules have large empty areas.

**Strengths** Few vertices, exact AA without MSAA, identical math to the CPU reference (verified with tolerance), no tessellation cache to manage for boxes.

**Weaknesses / pitfalls** Per-pixel SDF and erf-loop shadows are expensive on GC2000 (the edges of a large box, all of a small one); diagonal polyline segments draw their whole bounding quad (overdraw); a spinner arc is many segment quads, each running the segment branch math; gradients use trig per pixel (`radians/cos/sin`). Many classes means many draw calls when they interleave (G8).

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

**Weaknesses / pitfalls on weak GPUs**:

**Knobs**: `Painter::with_clip_rect`, `Ui::set_clip_rect`/`shrink_clip_rect`; `TessellationOptions::debug_paint_clip_rects` to see them; `debug_ignore_clip_rects`.

#### zelazo

**What it does**
- Layout computes for each node the intersection of all ancestor clips (`Command::clip`, `crates/zelazo-scene/src/op.rs`); a node with a border clips its children inside the border.
- GPU, plain classes: per-fragment clip with a 1 px soft edge, `edges = clamp(point+0.5-clip.xy)*clamp(clip.zw-point+0.5)` (`crates/zelazo-gpu/src/gl/scene.frag:243-245`); the quad itself is not shrunk.
- GPU, fast class: the clip is applied per vertex by clamping the quad corners to the clip (`crates/zelazo-gpu/src/gl/fast.vert:22`), so clipped pixels are never shaded; only allowed when the clip is on whole pixels or contains the whole quad (`crates/zelazo-gpu/src/gl/kinds.rs`).
- Glyphs are also cut to their text command bounds (`instances/mod.rs`) and glyph quads fully outside the visible area are dropped at build time (`instances/mod.rs`), and lines of a long text above or below it are not looked at (`TextEngine::runs_between`); commands whose bounds miss the window are skipped (`instances/mod.rs`).
- Scissor is used only for damage regions (G9), not for clips. No stencil.
- CPU renderer: clip masks; whole-pixel clips are written by `memset` rows (`crates/zelazo-raster-cpu/src/clip.rs`), clip changes counted in `RenderStats::clip_changes`.

**Where** `gl/fast.vert`, `gl/scene.frag`, `gl/kinds.rs`, `scene/instances/mod.rs`, `crates/zelazo-raster-cpu/src/clip.rs`, `crates/zelazo-raster-cpu/src/bounds.rs`.

**Cost per frame** Free for fast quads (vertex clamp); for plain classes 2 extra clamps and a `vec4` varying per fragment, and clipped-away pixels of a quad are still rasterized and shaded.

**Strengths** No state changes or draw-call breaks for clips (unlike scissor-per-clip renderers such as egui); correct fractional clips.

**Weaknesses / pitfalls** A plain quad partly outside its clip (rounded row half scrolled out) shades its whole area; the scene builder does not cull nodes outside their clip, so a 400-row list builds commands for all rows every time they move (G11); fractional clips demote glyphs to the plain class.

**Knobs** None.

### G7 Images and textures

**Comparison:** egui: RGBA8 textures, every full update reallocates with glTexImage2D, mipmaps regenerated. zelazo: named lazy assets, one texture per source and size, GPU YUV for video, undrawn textures kept within a budget, but every image is its own draw call. zelazo wins for video, egui is simpler for many small icons (atlas-free but still per-texture draws).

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
- Each icon texture/size is its own draw-call break: text -> icon -> text = 3 draw calls
- Images drawn much smaller than their texture alias with plain `LINEAR`; `mipmap_mode: Some(Linear)` costs `glGenerateMipmap` on every upload.

**Knobs**: `TextureOptions` (`LINEAR`, `NEAREST`, wrap modes, `mipmap_mode`); `TextureHandle::set` / `set_partial`; `Options::reduce_texture_memory`; `Painter::register_native_texture` for GL-side images.

#### zelazo

**What it does**
- Sources: `Op::Image { source, tint }`, `Op::Video`, `Op::Canvas` reference names; pixels come from `Assets` (`crates/zelazo-raster-cpu/src/assets.rs`).
- `SharedAssets` (`assets.rs`): `Arc<RwLock<HashMap<name, Stored>>>`; `replace(name, Rgba8Image)` returns a versioned source (`name`, `name#2`, ...) so views redraw; `replace_png(name, bytes)` stores the PNG undecoded with its IHDR size and decodes on first `image()` through a `OnceLock` (`assets.rs`; the decoded image is then kept forever).
- `SvgAssets` (`crates/zelazo-svg/src/lib.rs`): source strings like `gear@24x24#colors`; each requested size is rendered once by imagia into an RGBA mask (white, tinted by `foreground`) and cached in a `Mutex<HashMap<source, Option<Arc<Rgba8Image>>>>` without eviction (`lib.rs`). `add_lazily(name, &'static [u8])` parses the file only on first draw/measure (`lib.rs`; spinner first frame 405 -> 393 ms).
- Per frame the window thread snapshots the pixels the list references (`Media::of`, `crates/zelazo-shell/src/frame.rs`) so the render thread draws a consistent frame.
- GL upload (`crates/zelazo-gpu/src/gl/media.rs`): one texture per (kind, source), RGBA8, LINEAR filtering; reupload when the `Arc` of the pixels changed (`scene/pixels.rs`); straight alpha premultiplied on upload by a full scan (`pixels.rs`, opaque images borrowed as-is); textures not drawn in the previous frame stay while they fit in 16 MiB (`UNDRAWN_BUDGET`, `scene/pixels.rs`), the least recently drawn deleted first. Media quads are `volatile` and rebuilt every frame (`instances/mod.rs`).
- Video: `Videos` hub; RGBA frames uploaded directly; NV12/I420 uploaded as R8/RG8 (LUMINANCE/LUMINANCE_ALPHA on GLES2) planes and converted to RGBA by a small GPU pass (`crates/zelazo-gpu/src/gl/yuv.rs`, `gl/yuv.frag`), on the CPU where the driver cannot draw into the texture (`media.rs`). A new frame damages only its command's rect without a view rebuild (`Harness::take_video_frames`, `crates/zelazo-shell/src/session.rs`).
- CPU renderer: opaque images on whole pixels copied row by row, scaled ones sampled bilinearly from a shrunk level of the image (`draw_placed`, `crates/zelazo-raster-cpu/src/media.rs`; `ImageLevels`).

**Where** `crates/zelazo-raster-cpu/src/assets.rs`, `crates/zelazo-svg/src/lib.rs`, `crates/zelazo-shell/src/frame.rs`, `crates/zelazo-gpu/src/gl/media.rs`, `scene/pixels.rs`, `gl/yuv.rs`, `scene/media.rs` (wgpu).

**Cost per frame** O(media commands) lookups twice per frame (window-thread snapshot with `RwLock`/`Mutex` + `HashMap` + string parsing; render-thread linear scan of `entries` by source string, `media.rs`), plus a full-texture upload when the `Arc` changed.

**Strengths** Lazy PNG decode and lazy SVG parse cut startup; versioned sources make image replacement explicit; YUV converted on the GPU; snapshot avoids tearing between threads.

**Weaknesses / pitfalls** One texture per image and per SVG size: every distinct icon breaks the batch (one draw call + texture bind per icon run); whole-texture reupload for any change (no sub-rect updates for video); premultiply scan per upload; decoded PNGs and SVG rasters never freed.

**Knobs** `SharedAssets::replace_png`, `SvgAssets::add_lazily`, `Element::image` and `Element::video` with `MediaFit`; no knob for filtering, atlas packing or texture eviction policy.

### G8 GPU submission

**Comparison:** egui: one branch-free shader, 20-byte vertices, two glBufferData per draw call. zelazo: seven programs by quad class, 96-byte instances expanded to 4 indexed vertices (416 B per quad) on GLES2, uploads only changed ranges. egui wins on bytes per shape and program switches; zelazo wins on uploads when little changes.

#### egui

**What it does**
- One program, compiled once in `Painter::new` (`egui_glow-0.37.0/src/painter.rs:184-214`). GLSL version from `GL_SHADING_LANGUAGE_VERSION`: GL 1.20/1.40 or ES 1.00 (`#version 100`, attribute/varying, used on GLES2) / ES 3.00 (`shader_version.rs:22-71`). `#define NEW_SHADER_INTERFACE` and `#define DITHERING 0|1` are prepended; dithering is a preprocessor `#if`, not a runtime branch.
- Vertex shader (`egui_glow-0.37.0/src/shader/vertex.glsl`): `gl_Position = (2*pos.x/screen.x - 1, 1 - 2*pos.y/screen.y)` in points; outputs `v_rgba_in_gamma = a_srgba / 255.0` (vec4) and `v_tc` (vec2). Uniforms: `u_screen_size`, `u_sampler`.
- Fragment shader (`shader/fragment.glsl`): `precision highp float` if `GL_FRAGMENT_PRECISION_HIGH`, else `mediump` - so on GLES2 with highp support both varyings (6 floats) are highp. Computes `texture2D(u_sampler, v_tc) * v_rgba_in_gamma` (multiplication in gamma space, "the only way to get text to look right"), then if `DITHERING`: interleaved gradient noise from `gl_FragCoord.xy` (2 MAD, 2 `fract`), scaled by 0.95/255, added to rgb. No branches. A texture fetch happens for every fragment, also for untextured shapes (they sample the white texel at UV (0,0) of the font atlas, `epaint-0.37.0/src/lib.rs:99`).
- Vertex format: `epaint::Vertex` `#[repr(C)] { pos: Pos2 (2x f32), uv: Pos2 (2x f32), color: Color32 (4x u8) }` = 20 bytes (`epaint-0.37.0/src/mesh.rs:4-24`). Attributes: `a_pos` 2x FLOAT, `a_tc` 2x FLOAT, `a_srgba` 4x UNSIGNED_BYTE not normalized (divided in the shader) (`painter.rs:222-248`). Indices `u32`, drawn as `GL_UNSIGNED_INT` (`mesh.rs:66`, `painter.rs:494-499`); on GLES2 this needs `OES_element_index_uint`. `Mesh::split_to_u16` exists but egui_glow does not use it.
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
- Dithering on by default (`NativeOptions::dithering = true`, `eframe-0.37.0/src/epi.rs:500`): extra ALU on every fragment; 6-9% of raster time on llvmpipe; on a fill-bound Vivante pure cost on flat palettes.
- highp varyings (vec4 + vec2) whenever the driver reports highp in fragments; on this GPU several highp varyings alone cost about a third of the frame rate; egui gives no way to request mediump except `shader_prefix`, which eframe always passes as `""` (`glow_integration.rs:297-302`). Guess: a custom build with mediump would be faster.
- Every pixel is blended and textured; no early-out for opaque fills.

**Knobs**: `NativeOptions::dithering` (the application sets `false`, the port's shell crate); `glow_options.shader_version` (force ES 1.00 / 3.00); `glow_options.hardware_acceleration`; `NativeOptions::multisampling`, `depth_buffer`, `stencil_buffer` (config only, egui does not use them); `TessellationOptions::feathering`; `egui_glow::Painter::new(gl, shader_prefix, ..)` when not using eframe.

#### zelazo

**What it does**
- glow renderer (`crates/zelazo-gpu/src/gl/scene.rs`): one dynamic VBO (`capacity` doubles to the next power of two, min 1024 quads, `scene.rs`, `scene/mod.rs`). GLES3/GL: instanced, 96 bytes per quad, `glDrawArraysInstanced(TRIANGLES, 0, 6, n)` with 5 divisor-1 attributes re-pointed per draw call because ES 3.0 has no base instance (`scene.rs`). GLES2: each quad expanded on the CPU to 4 vertices of `corner(8 B) + Instance(96 B)` = 104 B, 416 B per quad (`gl/vertices.rs`), `glDrawElements(TRIANGLES, UNSIGNED_SHORT)` through a static index buffer of 16384 quads (the attributes move per piece past it) or the merged order.
- Upload: only changed ranges from `KeptQuads` (`scene.rs`); more than `MAX_UPLOADS = 64` ranges become one span (`scene/mod.rs`); a background quad sits after the frame's quads for region repaints.
- Batching: `batches` cut the paint-ordered quads where the media texture changes (`crates/zelazo-gpu/src/scene/batch.rs`); `runs` cut them further where the shader class changes (`crates/zelazo-gpu/src/gl/kinds.rs`). One draw call per run, in paint order, no reordering. `SceneFrameStats::draw_calls` = runs (`gl/scene.rs`).
- Shader classes (`gl/kinds.rs`): `Fast` (fill without radius whose quad is the box on whole pixels, or glyph, under a whole-pixel or containing clip) uses `fast.vert/frag`: vertex-side clip clamp, 2 varyings (`vec4 v_color`, `vec3 v_texel`), fragment = `color * mix(texture(atlas).r, 1.0, v_texel.z)` (one texture fetch even for boxes) (`gl/fast.vert:1-28`, `gl/fast.frag:1-10`). `Plain` (fills/strokes with SDF, glyphs not fast), `Shadow`, `Media`, `Segment`, `Triangle`, `Gradient` share `scene.vert` (5 vec4 varyings) and `scene.frag` compiled with one `#define CLASS_*` so each program contains only its branch (`kinds.rs`). Plain still branches glyph vs box vs stroke at run time (`scene.frag:225-241`).
- Precision: `precision highp float` in every shader on GLES2/GLES3 (`crates/zelazo-gpu/src/gl/program.rs`); GLES2 is refused if fragment highp has < 23 bits or max texture < 512 (`gl/mod.rs`). Fast and Plain are built at start, the rest on first use (`kinds.rs`).
- State per frame: `plain_state` disables depth, stencil, cull, dither, scissor, blend, sRGB (`gl/mod.rs`); blending premultiplied `ONE, ONE_MINUS_SRC_ALPHA` (`gl/scene.rs`); per run: `use_program` + `uniform4f(u_target)` + `bind_texture` (+ 5 attrib pointers on GLES3) (`kinds.rs`, `scene.rs`).
- Colour: no sRGB conversion anywhere, colours are display-encoded (`gl/mod.rs`); `GL_DITHER` disabled; no dithering in shaders.
- wgpu renderer (`crates/zelazo-gpu/src/scene/renderer.rs`, `scene/shader.wgsl`): one uber-shader with all kinds, flat varyings, one draw call per texture change; same `Instance`, same kept quads.

**Where** `crates/zelazo-gpu/src/gl/{scene.rs,kinds.rs,program.rs,mod.rs,*.vert,*.frag}`, `scene/{batch,instances}`.

**Cost per frame** CPU: `runs()` classifies every quad every frame (O(quads), `scene.rs`), GLES2 expansion of changed ranges x6, `bufferSubData` per range. GPU: draw calls = runs x damage regions (G9); per pixel: fast class ~1 texture fetch + 1 mul; plain class SDF + clip + 5 highp varyings.

**Strengths** Program per class keeps the expensive branches off fast quads ("the same list scrolls at 30" instead of 5 fps, `kinds.rs`); vertex-side clip for fast quads; partial VBO uploads; program binary cache (G13).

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
- A 20x20 spinner costs a full-window frame.

**Knobs**: `App::clear_color`; `NativeOptions::viewport.transparent`; `glow_options.vsync` (X11 only). Partial redraw: none in stock (patch needed).

#### zelazo

**What it does**
- glow path (`crates/zelazo-shell/src/glow.rs`): the display list is drawn into a persistent frame texture `canvas` (an FBO, `crates/zelazo-gpu/src/gl/frame.rs`). If the frame is new or damage is unknown: clear + all runs; else the regions, merged down to `MAX_SCISSORED_REGIONS = 16` by the pixels a union adds (`zelazo_gpu::merged_regions`): for each region scissor, the background (a quad, or a scissored clear when it is translucent; wgpu draws the quad without blending), then every run (`gl/scene.rs`). Damage regions are grown by 1 px (`crates/zelazo-gpu/src/rects.rs`).
- Then the canvas is copied to the window back buffer with a full-screen textured quad (`frame.frag`, NEAREST), scissored to the regions the back buffer is missing: `stale_regions(buffer_age, damage, last_damage)` = this frame's damage for age 1, union with the previous frame's for age 2, whole frame otherwise (`crates/zelazo-shell/src/soft.rs`, `glow.rs`, `gl/frame.rs`).
- Swap: `eglSwapBuffersWithDamage` with the damage when the partial copy was possible, plain swap otherwise (`crates/zelazo-gpu/src/gl/context.rs`); surface created double-buffered (`context.rs`, Vivante's single buffer is left unattached).
- Debug overlay forces whole-frame copies for two frames (`glow.rs`).
- CPU path (`soft.rs`): the window thread copies damaged rows of the harness frame into a spare buffer (`frame.rs`), the render thread converts damaged RGBA rows to XRGB into the softbuffer buffer and `present_with_damage` (same buffer-age rule).
- `CpuGl` (`Renderer::CpuGl`): CPU frame regions uploaded with `glTexSubImage2D` into the canvas texture, then the same copy and damaged swap (`gl/frame.rs`, `glow.rs`).
- wgpu: frame texture copied (`copy_to`) or drawn to the surface texture, full present, no damage (`wgpu_painter.rs`).

**Where** `crates/zelazo-shell/src/{glow.rs,soft.rs,frame.rs,painter.rs,wgpu_painter.rs}`, `crates/zelazo-gpu/src/gl/{frame.rs,context.rs}`.

**Cost per frame** Little changed: scene pass limited to the damage by scissor (but every run is still submitted per region, all vertices transformed per region), plus a copy of the damage (age 1) to the window. Unknown age or overlay: full-screen copy of 1024x1280 RGBA every frame on top of the scene pass.

**Strengths** Damage tracked from the display-list diff, honoured end to end (scene pass, copy, compositor); the persistent canvas makes repaint of a region exact without redrawing the rest; CPU path writes only damaged pixels (llvmpipe avoided).

**Weaknesses / pitfalls** Always two passes (scene into FBO, then FBO to window): an extra texture read+write of the damaged area every frame that egui (drawing straight to the back buffer) does not pay; with 16 scissored regions the whole run list is replayed 16 times; damage beyond 16 regions repaints the full canvas; the 1 px growth defeats some region merges; on Vivante `GPU_VIV_EXT_RESOLVE=0` is needed or the buffer age/damage is not honoured; with weston g2d and wl_shm (CPU path) the compositor copies the whole buffer anyway (spinner cpu 20 fps, weston 68% CPU; cpu-gl 30 fps).

**Knobs** `ZELAZO_PARTIAL_PRESENT=0` (whole-frame copy and plain swap, `glow.rs`); `Renderer::Cpu` / `CpuGl` / `ZELAZO_RENDERER=cpu|cpu-gl`; `MAX_SCISSORED_REGIONS` and `MAX_REGIONS = 32` (diff, `crates/zelazo-scene/src/diff.rs`) and `MAX_UNSHOWN_REGIONS = 64` (`crates/zelazo-test/src/harness.rs`) are constants, not options.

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

**Strengths**: no invalidation bugs, no cache coherency logic; steady-state CPU is small on desktop.

**Weaknesses / pitfalls on weak GPUs**: the work that is not incremental (driver uploads, draw calls, full-window fill) is exactly what dominates on Vivante; repaint frequency control (G1) is the only lever without patches.

**Knobs**: repaint control (G1); `FrameCache` / `ctx.data` for app-side memoization; `ui.is_rect_visible` to skip work.

#### zelazo

**What it does, stage by stage**
- View: not rebuilt without a message or a read value changing (G2); `memo` subtrees moved, not rebuilt; scroll without rebuild unless `ViewCx::scroll(key)` was read (`crates/zelazo-test/src/input.rs`).
- Tree changes: `TreeChanges::{None, Nodes(marks), Spliced, All}` (`crates/zelazo-ir/src/changes.rs`); without marks every node's `Node::digest` (64-bit hash of all own fields, `crates/zelazo-ir/src/digest.rs`) is compared with the last frame's (`crates/zelazo-layout/src/changes.rs`).
- Layout: kept taffy tree, answers per leaf, only touched nodes placed (G3); `Frame::placed` lists nodes whose place may differ.
- Scene: `SceneMemory::build_from` (`crates/zelazo-scene/src/memory.rs`) looks only at marked nodes, `placed` nodes, noisy nodes and subtrees under a node whose inherited text style / fade / owner changed (`crates/zelazo-scene/src/memory/look.rs`); a repainted node whose new command has the same hash keeps the old `Arc<Command>` (`look.rs`); interaction (hover/pressed/focus) changes repaint only the affected nodes and their `part` children (`memory.rs`). `build_scene_with` from scratch is the reference, checked in tests (`E-APP-005`, `crates/zelazo-test/src/render.rs`).
- Diff: `diff(previous, next)` (`crates/zelazo-scene/src/diff.rs`) skips the common prefix and suffix by `Arc::ptr_eq` or (key, part), compares hashes there, matches only the middle run by key; damage = union of old and new `Command::bounds` coalesced (`diff.rs`), reordering -> full damage.
- Animator and spin modify only affected commands (`crates/zelazo-scene/src/animate.rs`, `crates/zelazo-scene/src/spin.rs`).
- GPU quads: `KeptQuads::update` (`crates/zelazo-gpu/src/scene/instances/kept.rs`) keeps the quads of a command whose `Arc` is the same at the same index and not volatile; a changed command with the same quad count is overwritten in place (and only uploaded if its bytes differ); a different count truncates and rebuilds everything after it.
- GPU buffers: only changed ranges uploaded (G8). Glyphs: atlas persistent. Textures: kept while drawn, and within a budget after that.
- Pixels: the canvas texture keeps the previous frame; only damage is redrawn and copied (G9). CPU path: `CpuRenderer::repaint` of regions on the kept frame (`crates/zelazo-test/src/render.rs`).

**Cost per frame (fixed O(commands) parts that run even for a 1-node change)**: `with_scroll_bars` copies the whole `Vec<Arc<Command>>` (atomic increments, `memory.rs`); `DisplayList::scaled` recreates every command when scale != 1 (`crates/zelazo-scene/src/scale.rs`, called at `render.rs`); `turn_lines` scans all commands (`spin.rs`); the animator does a `HashMap<NodeKey>` lookup per command whenever any motion exists and builds a new `seen` map per frame (`animate.rs`); `kept_commands` zip count (`render.rs`); `GlyphCheck` and `AssetCheck` scans (`render.rs`); `Media::of` over all commands (`frame.rs`); `KeptQuads::update` walks all commands; `runs()` classifies all quads (`gl/scene.rs`).

**Strengths** Every stage has a memory and a from-scratch reference checked in tests; reuse is exact (bits/hashes), so no stale-frame bugs reach users; `kept` counters in `stats.json` show what was reused.

**Weaknesses / pitfalls** The command hash includes the rect, so a moved node is a "new" command at every stage after layout (scene, diff, glyph check, quads, upload) even if only its position changed; the "rest rebuilt after a count change" rule in `KeptQuads` turns a glyph entering a clip into a rebuild of all later quads; several O(commands) passes per frame remain; scale != 1 defeats sharing entirely (every command new each frame) (guess: a device application runs `unscaled`, so the device did not pay this).

**Knobs** `ZELAZO_LAYOUT_MEMORY=0`; `Raster::{Checked, Incremental, OnDemand}` (`crates/zelazo-test/src/harness.rs`; a window uses `OnDemand` on GPU, `Incremental` on CPU, `window.rs`); `WindowOptions::unscaled`.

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
- No GPU scroll (no blit of the previous frame, no layer caching).
- Variable-height rows need own virtualization.

**Knobs**: `ScrollArea::show_rows`, `show_viewport`; `Spacing::scroll` (kinetic, rubber band); `ScrollArea::scroll_bar_visibility`, `animated`.

#### zelazo

**What it does** Wheel/drag -> `Harness::scroll_at` finds the innermost scrollable box under the point from the last layout's `hit_chain` (`crates/zelazo-test/src/wheel.rs`; the box keeps the wheel while it turns on) -> `scroll_to` stores the f64 offset in `UiStore`, rebuilds the view only if it read that node's scroll, marks dirty, dispatches `on_scroll` if handled (`input.rs`). Flicks glide on the app clock (`Harness::fly`, `crates/zelazo-test/src/pan.rs`). Scroll bars are commands added after the subtree (`memory.rs`). Offsets are clamped after layout (`render.rs`).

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
- A tiny spinner = full-window frames at display rate.
- `request_repaint()` (not `_after`) inside the animate helpers means each change also queues the extra settle frame.

**Knobs**: `Style::animation_time`; `animate_*_with_time`; `ctx.clear_animations()`; own frame-rate cap via `request_repaint_after`.

#### zelazo

**What it does**
- Colour transitions: nodes with a `motion` style get their fill/stroke/text/line/shadow colours interpolated by the `Animator` between the built list and the renderers, keyed by (node, part), appear/disappear fades with ghosts in the list only (`crates/zelazo-scene/src/animate.rs`); a running transition asks for the next frame at `now + 16 ms` (`animate.rs`) via `Harness::next_animation_ms` (`crates/zelazo-test/src/render.rs`).
- `Polyline::spinning(Spin::new(turn_ms, steps))` (`crates/zelazo-ir/src/shape.rs`): the line is laid out and built once; `turn_lines` rotates its points to the current step's angle each frame and asks for a frame exactly at the next step (`crates/zelazo-scene/src/spin.rs`); steps set the frame rate (30 steps of a 1 s turn = 30 fps).
- App-driven animation: `Task::after` timers or `ViewCx::appearing` (`cx.rs`), which rebuild the view (and everything downstream) per tick.

**Cost per frame of a spinner** With `Spin`: `render_frame` still runs (layout early-out, scene with nothing marked, animator scan of all commands, new `Command` for each turned line with rehash, diff, damage = arc bounds), then on the GPU only the segment quads of the arc are rebuilt and uploaded, scissored redraw and copy of the arc's box. Device: 30 fps at 12% app CPU (11-12%) vs egui 11%. Without `Spin` (port rebuilds `busy_indicator` with a `turn`): 30 fps at 18-19%; host profile ~1M Ir/frame: view 258k, scene 319k (of it `Theme::resolve` parsing `token/NN` 66M total), drop of old tree 163k, layout 163k.

**Strengths** Spinner and colour transitions need no view/layout work; frames are requested only when the animation actually moves (step-quantized), idle after the transition ends.

**Weaknesses / pitfalls** Any other animation (position, size, progress, opacity) requires view rebuilds through timers; even spin frames pay the fixed O(commands) passes (G10); segment quads of an arc are expensive per pixel on GC2000.

**Knobs** `Spin { turn_ms, steps }`; theme motion tokens (`Motion::Ease { duration_ms, curve }`, `Motion::Spring`); `frozen_clock`.

### G13 Startup

**Comparison:** egui: one small program and fonts in the binary, so its first frame is fast. zelazo: more programs (cached as binaries now), lazy fonts and assets. egui wins.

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
- Glyph warm-up is paid again for every new screen with new sizes (G4); no preload API.

**Knobs**: eframe features (`default_fonts`, `system_fonts`, `accesskit`, `wgpu` off to save binary/startup); `NativeOptions::viewport`, `centered`, `persist_window`, `persistence_path`; `glow_options.shader_version`.

#### zelazo

**What it does** `run_app` (`crates/zelazo-shell/src/window/shell.rs`): `Shell::new` (winit event loop), thread pool, `Runtime::new` builds the first view once (b939f13), harness (shared text engine, bundled fonts), `Shell::run` sets the program cache dir, font policy, wakers (`window/shell.rs`). On `resumed`: window created hidden, with a fixed winit theme when undecorated to skip sctk-adwaita's 100 ms portal wait (`crates/zelazo-shell/src/gfx.rs`); renderer chosen (G15); glow: EGL context, frame program, scene programs Fast and Plain (others lazily), atlas texture, YUV converter; the startup report prints timings ("context N ms, frame programs N ms, scene programs N ms", `crates/zelazo-shell/src/glow.rs`); window shown after the AccessKit adapter attaches (`window.rs`); first frame.
- Program binary cache (`crates/zelazo-gpu/src/gl/cache.rs`): `glGetProgramBinary` files named by hash of driver strings, level, sources, attributes; GLES2 needs `GL_OES_get_program_binary`.
- Theme TOML parsed once (4883c7d); SVGs and PNGs lazily (G7).

**Device numbers** First frame 0.87 s originally (0.79 with bundled fonts only) vs egui 0.21 s; GL context 60 ms, frame programs 45 ms, scene programs 205 ms before the cache; with the cache programs 247 -> 2 ms, first frame 874 -> 463 ms; with portal fix and lazy system fonts 401 ms; latest 380 ms vs egui 234-255 ms; list screen first frame 525 ms vs 254 ms (stages: view 58 ms, layout 29 ms, scene 16-22 ms). Startup CPU profile: kernel 31% (dcache flush, page zeroing), port fluent i18n 12%, libxkbcommon 11.6%, toml ~4%.

**Weaknesses / pitfalls** Without a writable cache dir every start compiles programs (hundreds of ms on Vivante); the default cache dir is `~/.cache`; first frame lays out and builds every node (no virtualization means O(rows) first frame).

**Knobs** `WindowOptions::gl_program_cache` (`GlProgramCache::{User, Off, At(dir)}`) / `ZELAZO_GL_PROGRAM_CACHE=0|off|<dir>` (`crates/zelazo-shell/src/options.rs`); `bundled_fonts_only`, `system_fonts_at_start` / `ZELAZO_SYSTEM_FONTS`; `WindowMode::{Borderless, Fullscreen}` (fixed theme, no portal wait); `ZELAZO_QUIET=1` (no startup report); `startup_report` callback.

### G14 Memory

**Comparison:** egui: a wide RGBA atlas on CPU and GPU, per-frame mesh allocations. zelazo: per-node parallel memories, an R8 atlas of 256 KiB that grows, and the frame texture. egui is a few MiB lighter (36-37 vs 40-49 MiB).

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

**Weaknesses / pitfalls**: the atlas is wide RGBA even for gray glyphs; growth/reset spikes;

**Knobs**: `Options::reduce_texture_memory`; drop `TextureHandle`s; `ctx.forget_all_images()` (loaders); `ctx.memory_mut(|m| m.data.remove..)`.

#### zelazo

**Main consumers**
- GPU: glyph atlas 512^2 x 1 B = 256 KiB, up to 4096^2 = 16 MiB (`scene/mod.rs`); canvas texture = window size x 4 B (1024x1280: 5 MiB) plus the EGL back buffers; one RGBA texture per image / SVG size / video source (16 MiB of those not drawn are kept); instance VBO power-of-two of quads x 80 B (x 528 B per quad on GLES2: 1024 quads = 528 KiB); overlay renderer with its own atlas when F12 is used (`glow.rs`).
- CPU: previous and current `Node` trees (old one freed on `zelazo-discard`), handler maps, `LayoutMemory` (taffy tree, styles, boxes, contents digests), `Placed` layout (`Arc<NodePath>` per node), `SceneMemory` (`Seen` per node, kept commands), the shared display list, `Animator` maps, `KeptQuads` + `Quads` vectors, text caches (two generations, up to 64k entries each cache, turn after 8192 new), `GlyphCheck` set (up to 65536 hashes, then cleared, `crates/zelazo-raster-cpu/src/glyphs.rs`), `SvgAssets.drawn` and decoded PNGs (never evicted), the CPU frame only when a screenshot was asked (`Raster::OnDemand`) or the CPU path is used (frame + spare buffer).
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

**Weaknesses / pitfalls**: no automatic fallback from wgpu to glow at runtime (both must be built and the app must choose); under Xvfb glow picks GLX (no buffer age)

**Knobs**: eframe features `glow`, `wgpu`, `wgpu_no_default_features`, `x11`, `wayland`; `NativeOptions::renderer`; `glow_options.hardware_acceleration` (`Required`/`Preferred`/`Off`); `glow_options.shader_version`.

#### zelazo

**What it does**
- `Renderer` (`crates/zelazo-shell/src/options.rs`): `Auto` (default), `Gpu` (wgpu), `Glow`, `Cpu` (vello_cpu frame into softbuffer), `CpuGl` (vello_cpu frame uploaded to a GL texture by glow); `ZELAZO_RENDERER=cpu|cpu-gl|gpu|wgpu|glow` overrides only `Auto` (`options.rs`).
- `Auto` order (`crates/zelazo-shell/src/gfx.rs`, `wgpu_painter.rs`): wgpu (Vulkan, GL, ...) -> if no adapter, or the adapter is known to leave the window blank (Vivante GL, `gpu.blank_window()`), glow -> CPU. A wgpu surface with only sRGB formats keeps the CPU frame presented through `FramePresenter` (`wgpu_painter.rs`).
- glow levels tried in order GLES 3.0, desktop GL 3.3, GLES 2.0, on Windows desktop GL first (`GlLevel::ALL`), each must create a context and build the programs (`glow.rs`); `ZELAZO_GL_API=gles3|gl|gles2` forces one. glutin: EGL on Linux and the BSDs, WGL on Windows.
- Cargo features: `zelazo-shell` `default = ["wgpu", "glow", "wayland-csd", "live"]` (`accessibility` is opt-in), `wgpu = ["zelazo-gpu/wgpu"]`, `glow = ["zelazo-gpu/glow"]` (`crates/zelazo-shell/Cargo.toml`); `zelazo-gpu` `wgpu = ["dep:wgpu", "dep:pollster"]`, `glow = ["dep:glow", "dep:glutin", "dep:raw-window-handle"]`; the CPU renderer is always built. Asking for a renderer not built fails with an error naming the feature (`gfx.rs`). wgpu 30 with vulkan, gles, dx12, metal backends.
- CPU renderer: vello_cpu 0.5 at the `Reference` SIMD level (`crates/zelazo-raster-cpu/src/level.rs`, `canvas.rs`); decision 71 in `docs/DECISIONS.md`, numbers in `docs/results/VELLO_CPU_SPIKE.md`.

**Weak GPUs**: wgpu GL on Vivante leaves the window blank, so `Auto` ends on glow (`gpu.blank_window()`).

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

**Knobs

#### zelazo

**What exists**
- Debug overlay (F12, `WindowOptions::debug_overlay`, `ZELAZO_DEBUG_OVERLAY=1`): outlines of repainted regions, paint/present time, per-stage times (view, layout, scene, raster), nodes changed/placed, commands kept, renderer counters; drawn as a separate display list by its own renderer (`crates/zelazo-shell/src/session.rs`, `crates/zelazo-shell/src/overlay.rs`).
- `WindowStats` via protocol method `window` and `stats.window` (`crates/zelazo-test/src/window_stats.rs`): presented frames, uploaded bytes/regions, last/slowest paint us, present us, frame interval, backend, render thread, instances, glyphs, draw calls, atlas glyphs, textures, missing media, `stages {update_us, view_us, layout_us, scene_us, fonts_us, raster_us}`.
- `stats.json` per frame: nodes, commands, damage kind/regions/area %, `kept {changed_nodes, solved_nodes, placed_nodes, kept_commands}` (`crates/zelazo-test/src/render.rs`).
- `SceneFrameStats` (`crates/zelazo-gpu/src/stats.rs`): drawn/skipped commands, instances, glyphs, instance bytes, draw calls, glyphs rasterized, atlas resets, textures, uploads.
- Startup report: system, environment variables in effect (`crates/zelazo-shell/src/startup.rs`), every backend tried with the error, context/program timings.
- From-scratch checks in tests: `Raster::Checked` compares repaint vs full render (`E-RENDER-003`), layout and scene memory vs scratch (`E-APP-005`), GPU vs CPU with tolerance.
- Tools: `zelazo-bench` + `just stable_benchmark`, `perf record`, host callgrind.

**Knobs** The environment variables are in the table of [`DEBUGGING.md`](DEBUGGING.md), the options of a window in `WindowOptions` (`crates/zelazo-shell/src/options.rs`).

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
2. Tiny, portable GPU path: one GLSL program, works on GLES2 / GL 2.0 / WebGL1, nothing to compile at runtime beyond it; instant screen transitions.
3. Steady-state CPU work in egui itself is small (pass + tessellation well under 1 ms on an A53), and galleys carry ready meshes so text is nearly free once laid out.
4. Simplicity and debuggability: no retained tree, no invalidation bugs, everything (shapes, primitives, vertices) inspectable headless.
5. Feathering AA and pixel snapping give crisp UI without MSAA.

**5 biggest weaknesses (on Vivante GC2000, GLES2)**
1. No partial redraw: every frame clears, redraws and presents the whole 1024x1280 window, even for a spinner (fixable only with a patch: PR #8791).
2. Draw calls split on every clip-rect or texture change (50-160 per screen in the port), each with two `glBufferData` re-uploads; the GL driver is ~90% of the UI thread.
3. Fragment cost on every pixel: always blended, always a texture fetch, highp varyings when available, dithering on by default.
4. Nothing geometric is cached: full re-tessellation and full vertex upload every frame; full `glTexImage2D` for every video frame.
5. Repaint traps: `request_repaint()` = 2 frames, stock `Spinner`/`ProgressBar` and kinetic scroll run at display rate; glyph warm-up stalls the first frame of each new screen.

#### zelazo

| Group | zelazo in ~10 words |
|---|---|
| G1 Scheduling | winit Wait; redraw on change; one frame in flight on render thread |
| G2 UI build | Retained Elm view rebuilt per message; keys; memo moves subtrees |
| G3 Layout | taffy on own tree; digest changes; answer memo; touched placement |
| G4 Text | Parley shaping, 2-gen caches, skrifa+vello_cpu glyphs, R8 atlas of 512 growing to 4096 |
| G5 Shapes | One 80 B quad per shape; analytic SDF coverage per pixel |
| G6 Clipping | Per-fragment soft clip; vertex clamp for fast quads; no scissor |
| G7 Images | Named assets, lazy PNG/SVG, one texture per source, GPU YUV |
| G8 Submission | Runs per shader class+texture; 7 programs; GLES2 6x vertex expansion |
| G9 Present | Damage-scissored redraw into FBO, damaged copy, swap with damage |
| G10 Incrementality | Every stage memoized and checked; rect in hash breaks moved reuse |
| G11 Scrolling | No view rebuild; O(rows) placement, scene, quads unless virtual |
| G12 Animation | Animator recolors and Spin turns lines without view/layout |
| G13 Startup | Program binary cache, lazy fonts/SVG/PNG; 380 ms vs 234 ms |
| G14 Memory | Per-node parallel memories, a growing atlas, canvas; 40.6 vs 37 MiB |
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
