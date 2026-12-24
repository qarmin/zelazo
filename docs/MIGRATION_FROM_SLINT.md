# Migrating from Slint to zelazo

For people and agents who move an existing Slint application to zelazo. It is written from four real ports: `krokiet_zelazo` (Krokiet, a 14k line desktop application, look 1:1 with the Slint original), `cedinia_zelazo` (Cedinia, the Android and phone variant of the same scanner), `dcmki_viewer` (a DICOM viewer, first split into a UI-free library, then ported) and `mykrut` (a file manager rewritten on zelazo, the Slint implementation kept in git history as the behavior reference). They are separate repositories next to this one; where a fact comes from them it says so. `BEST_PRACTICES.md` is the general guide to building an application, this file only adds what is specific to leaving Slint. Another toolkit: `MIGRATION_FROM_EGUI.md`.

## What changes in one paragraph

Slint is a declarative DSL (`.slint`) with properties, bindings and callbacks, glued to Rust through generated code. zelazo has no DSL: the UI is Rust. State is one struct that implements `zelazo_app::App`, every user action is a `Msg` variant, `update(msg) -> Task<Msg>` is the only place that changes state, and `view(cx) -> Element<Msg>` builds the whole tree from the state. There are no bindings, no two-way properties, no `Weak` handles and no `invoke_from_event_loop`: background work is a `Task` or an `Inbox` that sends messages. Every node has a string key that tests, the control protocol and agents address (the counterpart of `accessible-label` and of Slint's element ids, but mandatory and stable). The model is described in `DECISIONS.md` and `ARCHITECTURE.md`.

What you get in exchange: no generated code and no 40 to 250 second UI compile (numbers in `COMPARISONS.md`), a UI an agent can drive and test without a window, deterministic screenshots, incremental frames, a license of MIT OR Apache-2.0, and the same code for desktop, a device and Android. What you lose: the `.slint` designer view and live preview of a DSL (zelazo has theme and node hot reload and `just dev`, see `DEBUGGING.md`), native-looking std-widget styles (fluent, material, cupertino: the themes here are zelazo's own and a port that wants the Slint look draws it, see "The look" below) and the compile-time check of the UI file.

## Concept map

Crate names are the ones of the `zelazo` facade (`zelazo::app`, `zelazo::widgets`, `zelazo::theme`, `zelazo::i18n`, `zelazo::test`); the standalone crates are `zelazo-app`, `zelazo-widgets` and so on.

### Structure, state and events

| Slint | zelazo |
|---|---|
| `.slint` file, `component`, `export component` | A Rust function returning `Element<Msg>`; the application's own widget crate on `zelazo-app` primitives (`krokiet_zelazo/widgets`) |
| `export component MainWindow inherits Window` and `slint::include_modules!()` | `impl App for Krokiet` (`zelazo_app::App`: `update`, `view`, `init`, `windows`, `window_view`, `window_changed`, `close_requested`, `on_close`) and `zelazo_shell::cli::Common` for the command line |
| `in`, `out`, `in-out` property | A field of the application state; there is no property boundary between Rust and the UI |
| Property binding (`width: parent.width / 2`), two-way binding `<=>`, `pure function` | Computed in `view` or a plain Rust function; a derived value that is expensive is stored by `update`; a subtree that rarely changes goes to `ViewCx::memo` |
| `callback clicked()` and `ui.on_clicked(...)` | A `Msg` variant; `.on_press(Msg::Clicked)`; with a payload `.on_change(\|value\| Msg::X(value))`, `.on_input`, `.on_toggle`, `.on_select` of the widget builders |
| Callback that returns a value | Compute it in `view` or in `update` and store it; nothing in the view can answer a question synchronously |
| `init => {}` | `App::init() -> Task<Msg>` (runs once, before the first frame, not on a replayed log) |
| `changed prop => {}` | An arm of `update` that follows the message that changed the value; a function called at the end of `update` for derived state (`follow_x`) |
| `states [...]` and `transitions` | A Rust `if` or `match` on state in `view`; transitions are `motion` (below) |
| `if cond : Element` and `for x in model` | Rust `if`, `Option` as children (`with_children`), `.iter().map(...)` |
| `visible: false` (keeps its space) | There is no `visible`: build nothing and keep a same-size spacer when the layout must not move, or give the node `opacity` 0 (it keeps its space) |
| `global Foo { in-out property ... }` | Fields of the state, theme tokens (colors, spacing), the `Catalog` (translations); a singleton the whole app reads is `ViewCx` for theme and sizes, the state struct for the rest |
| `Rc<RefCell<..>>` shared state between callbacks (Krokiet's `Callabler` modules, `Weak<MainWindow>`) | Not needed: `update` owns `&mut self`; shared services are `Arc` handles inside the state |
| `Window` properties (`title`, `min-width`, `no-frame`, `scale-factor`) | `WindowOptions` (mode resizable, fixed, borderless, fullscreen), `Task::set_title`, `Task::set_zoom(0.5..=3.0)`, `ViewCx::window`, `App::window_changed` (size, scale, focus, maximized, full screen), `App::on_close`; `set_minimized`, `set_maximized`, `set_fullscreen`, `set_size`, `set_position` of `slint::Window` are `Task::window(WindowRequest)`, `on_close_requested` is `App::close_requested` |
| Several windows, `PopupWindow` as a window | `App::windows()` and `window_view(id, cx)`; a popup is a layer, not a window (below) |

### Background work and time

| Slint | zelazo |
|---|---|
| `std::thread::spawn` + `weak.upgrade_in_event_loop(\|ui\| ...)` | `Task::run(\|\| Msg::Done(result))` for one answer; the result arrives in `update` like a click |
| Channel and a progress thread (Krokiet's scan) | `Task::stream(\|sender\| { sender.send(Msg::Progress(n)); Msg::Done })`; `zelazo::app::Sender` is exported (`Inbox` and `Sender`) |
| Events with no end (a device, a watcher) | `Inbox<Msg>`: the thread gets a `Sender`, the window wakes by itself; `Harness::listen(&inbox)` in tests |
| `slint::Timer` (single shot or repeated) | `Task::after(duration, msg)` and `Task::timer(name, duration, msg)` (named, pausable, replaceable, cancellable); both are one-shot, a repeating timer re-arms itself in `update` |
| Generation counter against stale results (Cedinia) | The same idea, in the message: a number or ticket in the `Msg` and a check in `update`; see "Day to day" in `BEST_PRACTICES.md` |
| Stop flag in an `Arc<AtomicBool>` | Unchanged: it belongs to the worker (`czkawka_core` tools in both ports), the message only sets it |
| `spawn_local`, async | The core has no async runtime; `Task::run` takes a blocking closure, an application may start its own runtime inside it |
| Notification, sound, clipboard (Rust crates in Krokiet) | `Task::notify`, `Task::play_sound`, `Task::copy_to_clipboard`, `Task::read_clipboard`, `Task::read_clipboard_data` (a copied picture as `image/png`) and `Task::copy_data_to_clipboard`, `Task::copy_files_to_clipboard`, `Task::start_file_drag` (files dragged out of the window, X11), `FileDialog` / `Task::pick_files`, `Task::share_text`, `Task::haptic`, `Task::open_url` (instead of the `open` crate) |

### Lists and tables

| Slint | zelazo |
|---|---|
| `ListView` over `ModelRc<VecModel<T>>` | `virtual_list(cx, key, name, count, row_height).build(\|i\| row(i))`: a plain `Vec<T>` in the state and a row function; only the rows in view are nodes. Rows of different heights: `.row_heights(&RowHeights::new(..))`, built once and kept in the state |
| `GridView` | `virtual_grid`; cells that share the free width of a row, or with `.fixed_width()` keep theirs (a file manager) |
| Images in `ListView` rows loaded lazily when a row shows (`Image` with `source` from a callback) | `.on_visible(\|rows\| Msg::Visible(rows))` on the built `virtual_list`: `update` starts a `Task` that decodes thumbnails for the new range only and answers with `Msg::Thumb(index, image)`, stored with `SharedAssets::replace`; keep an LRU of decoded pictures (about 256 KB each at 256 px) and evict by distance from the range. No fixed limit on rows with thumbnails is needed (Cedinia had one of 150 by mistake) |
| `StandardListView` | `select_list` |
| `StandardTableView` and Krokiet's own `SelectableTableView` | `table` with `TableState` (widths, sort, selection from the application, one `TableInput` per action; several rows with `Table::selects_many` and `TableState::chosen`); Krokiet's own multi-select, column lock and squeeze drag, zebra rows and group headers are an application widget on `virtual_list` (`krokiet_zelazo/widgets/src/table.rs`, `table_drag.rs`) |
| `FilterModel`, `SortModel`, `MapModel` | Sort and filter in `update`, keep the index `Vec` the view reads; `ModelExt` chains disappear. A filter that runs on every key belongs in a `Task::run` with a generation number (Krokiet File Search does it in `file_search_job.rs`) |
| The `u64` in a model trick, batching `set_vec` | Not needed: rows are Rust structs, a model is a `Vec` |
| `TreeView`-like custom lists | `tree_view` with `TreeState` |
| Large text, `TextEdit` with 50k lines | `code_editor` and `text_area`; the stock editors do not choke on size |

### Widgets (std-widgets)

| Slint | zelazo (`zelazo-widgets`) |
|---|---|
| `Button` (primary, enabled) | `button(cx, key, label).primary().disabled(b).on_press(msg)`; `.icon_only(icon)`, `.with_icon(icon)`; kinds `primary`, `secondary`, `ghost`, `danger` |
| `CheckBox`, `Switch` | `checkbox(cx, key, label, checked).on_toggle(f)` (`checked` also takes `CheckState::Mixed`), `switch(..)` |
| `ComboBox` | `dropdown(cx, key, name, &options, &DropdownState, width, on_input)` with `DropdownState::apply(input, &options)` in `update`, or `combo_box` where a long list is searched by typing; Krokiet draws its own `widgets/src/combo.rs` to match Slint |
| `LineEdit`, `TextEdit` | `text_input(cx, key, name, value).placeholder(..).build().on_input(f)` (at least `width_chars(20)` wide; `align`, `max_chars`), `text_area`; `input_group(cx, field)` for a prefix, a suffix, an icon or a clear button in the box of the field; the context menu Slint gives its fields is `with_text_menu(cx, field, Msg::TextMenu)` with one `text_menu` in the root of the window |
| `SpinBox`, `Slider` | `spin_box` (whole numbers), `drag_value` (fractional ones too), `slider(key, name, value, range)` (`.vertical(height)` for `orientation: vertical`), `range_slider` for two values |
| `ProgressIndicator`, `Spinner` | `progress_bar(key, name, 0.0..=1.0)`, `spinner`, `indeterminate_bar(key, name)` (a segment sliding along the bar on the window's clock) |
| `TabWidget` | `tabs(..)` (`.bar(map)` for a bar only, `.closable_bar`), `pager` |
| `GroupBox`, `Dialog` | `group_box`, `dialog(cx, key, title, body)`, `dialog_with_width`, `dialog_buttons` with `ButtonOrder` |
| `ScrollView`, `Flickable` | A container with `LayoutStyle::overflow_y: Overflow::Scroll`; `.drag_scrolls(None)` makes the mouse and touch drag it with kinetic glide; `ViewCx::scroll(key)` reads the offset, `scroll_to(request, y)` sets it, `ViewCx::scroll_place(key, name)` keeps a place for each content |
| `DatePicker`, `TimePicker` | `date_picker`, `time_picker`; also `color_picker`, `split_view`, `dock`, `drawer`, `menu_bar`, `snackbar`, `with_tooltip` |
| `Text` | `label`, `heading`, `muted`, `caption`, `link`, `rich_text` or `Element::text` plus a `Style` with a typography token |
| `Image`, `@image-url`, `colorize` | `Element::image(key, source)` with `SharedAssets` for pictures that change at run time, SVG icons by `SvgSource::new(name, w, h)` (in the text color around them or `.colors()` for their own); `video` for streams |
| `Path`, `Rectangle`, `Rectangle { drop-shadow-* }` | `Element::polyline` and `Polyline`, `line_chart`, `bar_chart`; a container with `Style` (`fill`, `border`, `radius`, `elevation`, gradients) |
| `Palette`, `StyleMetrics` | Theme tokens: `cx.theme()`, `cx.space(Space::Md)`, `cx.controls()`, `cx.radius(..)` |

### Layout

| Slint | zelazo |
|---|---|
| `VerticalLayout`, `HorizontalLayout` | `column(cx, key, Space::Md, children)`, `row(..)`: flexbox through taffy |
| `GridLayout` | `grid(..)` (CSS grid through taffy) |
| `horizontal-stretch`, `preferred-width`, `min-width` | `.grow()`, `.width(px)`, `.fill()`, `LayoutStyle::{size, min_size, grow, shrink}`; `.margin`, `.padding`, `.gap`, `.align_self` |
| `x`, `y`, `width`, `height` of a `Rectangle` outside layouts (pixel-exact design) | `Position::Absolute` in a container: a small `at(rect)` helper that builds the `LayoutStyle`; mix absolute and flex freely (`BEST_PRACTICES.md`, "Pixel-exact layout") |
| `Rectangle` fills its parent when alone; an element without size is 0x0 | Flexbox rules: a container sizes to its content unless it grows; `Element::fill()` and `grow()` do what the Slint stretch did |
| `Text { overflow: elide; wrap: no-wrap }` | `Element::ellipsis()` or `Style::text_overflow(TextOverflow::Ellipsis)`; `EllipsisAfter(n)` for n lines; `Element::ellipsis_middle()` (`EllipsisMiddle`) keeps the start and the end; `Clip`, `Visible` |
| Absolute `z`, `PopupWindow`, `visible` overlays | `Layer` (`Base`, `Popup`, `Modal`, `Keyboard`, `Tooltip`, `Drag`) set with `.layer(..)`; `.kept_in_window()`, `.anchored(..)`, `.over_window()` |

### Input

| Slint | zelazo |
|---|---|
| `TouchArea { clicked, pointer-event, has-hover, pressed }` | `on_press`, `on_pointer_down`, `on_pointer_up`, `on_double_press`, `on_middle_press`, `on_nav_press`, `on_context_menu`, `on_hover`, `on_hold`, `on_pointer_move` (`moved` without a button), `on_wheel` (`scroll-event`), `pressed_by` (the other buttons held); hover and pressed colors come from the theme's `-hover` and `-pressed` token variants without any property |
| `FocusScope { key-pressed }`, `forward-focus`, `focus()` | `on_key`, `on_shortcut` (heard before the focused node, stops at a modal), `on_key_up`, `forward_focus`, `Task::focus(key)`, `keeps_focus` |
| `PopupWindow` with `close-policy` | A node on `Layer::Popup` with `on_press_outside(Msg::Close)`; `context_menu(cx, key, items)` and `MenuItem` for menus, `dropdown` for combo lists |
| `ContextMenuArea`, `MenuBar` | `on_context_menu(\|press\| Msg::Menu(press))` plus `context_menu`; `menu_bar` is drawn by the application, not the system's |
| `DragArea`, `DropArea` | `carries` and `on_drag_over` with `drag_picture` beside the pointer; `on_drag`, `on_drop` and `on_drag_cancel` for the dragged node itself, `on_files` (files dropped in from outside); `selection_band` for a rubber band; files out of the window on X11 with `Task::start_file_drag` |
| `SwipeGestureHandler`, `ScaleRotateGestureHandler` | `drag_pages`, `on_slide`, `on_pinch` (`Pinch::rotation` is the turn of two fingers or a touchpad in radians, clockwise) |
| Long press with dead zone (Cedinia) | `on_hold(\|hold\| ..)` (`Hold::Started` after 500 ms, `Repeat`, `Released`; a release after the hold is no click) |

### Look, translations, animation

| Slint | zelazo |
|---|---|
| `Palette.color-scheme`, `dark-mode`, a `ColorPalette` global with ternaries | A theme: TOML with `extends = "dark"`, tokens `color.x`, `-hover`, `-pressed`, `-disabled`, `-selected` variants, `[space]`, `[radius]`, `[type.*]`; `Task::set_theme`, `Task::follow_system_theme(light, dark)`. Tokens used from code are constants (`krokiet_zelazo/widgets/src/tokens.rs`) |
| `animate x { duration: 150ms }` | `Style` `motion` token (`motion.quick`, `motion.spring`) for colors, opacity, translate and scale, sampled without a view build; `default_motion` per theme; `ViewCx::still()` for animations that run by themselves |
| `@tr("..")` or a Fluent global with string properties | `zelazo_i18n::Catalog` (Fluent, fallback locale, `text`, `text_with(id, &[("n", Arg::from(3usize))])`, `missing()`), message ids as constants generated by `rust_constants` in `build.rs` so a wrong id does not compile, the `pseudo` locale for overflow hunting; an application that already has `.ftl` files embeds them as they are (both Krokiet and Cedinia ports do) |
| `accessible-role`, `accessible-label` | `Element::role`, `Element::named`; the `accessibility` feature adds AccessKit |
| Slint testing backend, `i-slint-backend-testing` | `zelazo::test::Harness` (below) |
| Skia, femtovg, software renderer | CPU reference renderer, wgpu, glow; same display list, the GPU verified against the CPU |
| Live preview, `slint-viewer` | `just dev` hot reload (restarts in the state it had), a theme file reloaded live, `--screen ID --png` for one state in about a second |

## What must change

1. **State leaves the UI.** Everything Slint kept in properties and in globals (selection, open popup, scroll position that the app needs, text of a field) is a field of the state. Text fields are controlled: the widget sends `on_input`, `update` stores the value and may refuse it (a field rule is applied in `update`, the field then shows what it had).
2. **No UI thread handle.** Remove `Weak<MainWindow>`, `invoke_from_event_loop`, `upgrade_in_event_loop`, `Rc<RefCell>` hubs and the connection modules that registered callbacks (Krokiet's `connect_*` files). Each becomes a `Msg` arm. `Msg` is `Clone + Debug + Send`, so a worker result is a message, not a closure.
3. **Every node gets a key.** `button(cx, "scan", ..)`. Keys are constants or built by one function, unique in the window (see "Keys" below).
4. **The view is a pure function of the state.** It changes nothing and reads no clock. Time is a message.
5. **Text wraps by default.** Mark every one-line cell and label `ellipsis()`.
6. **Layout is flexbox, not Slint's constraint solver.** Port the structure (rows, columns, grow), not the property expressions. For a design measured in pixels use absolute rectangles.
7. **Styling moves to a theme and tokens.** No color or size literal in a screen: a token constant. The Slint `Palette` and `Colors` globals become the TOML theme.
8. **Translations are looked up by id** (or by the English wording through a map, as `krokiet_zelazo/widgets/src/i18n.rs` does to keep the views readable). A literal English string in a view is the usual leak (the Cedinia audit lists many).
9. **The build drops `build.rs` and `slint-build`.** `zelazo` is one dependency with cargo features (`wgpu`, `cpu`, `x11`, `wayland`, `svg`, `protocol`, `test`, `file-portal`, `accessibility`, ...); `BEST_PRACTICES.md` section 2 lists them.

## Pitfalls: what behaves differently

- **Text wraps and overflows.** A long path in a fixed-height row grows the row and gives `W-LAYOUT-003`. The fix is explicit: `ellipsis()`, or `TextOverflow::Visible` when the original let a line stick out of a short box. A button label does not shorten by itself either, and a column narrowed by a drag pushes its header label out of its box. `krokiet_zelazo` has a `controls::text_line` helper for the one-line case.
- **Keys are global in the window.** Two panes of the same list need prefixes in every row and cell (`mykrut` uses `t{tab}-row-3`). A panel shown twice is built in `ViewCx::scoped(name, ..)`, which puts the prefix there; elsewhere join keys with `NodeKey::joined` and build them in one function shared by the view and the tests. Never put `-row-` in a child key of a `virtual_list`.
- **A press goes to every node under the point.** A full-window backdrop under a card that closes on a press outside would also hear presses on the card; put `on_press_outside` on the card itself, and make a menu button and its menu one node, or the button's press closes the menu and the click reopens it.
- **Popups are layers, not windows.** A `Layer::Popup` list inside a `Layer::Modal` dialog lies over the later rows of the dialog and takes the presses there (`krokiet_zelazo` still has a workaround from before that, `Layer::Keyboard` for the open list of its combo). Shortcuts of nodes before an open `Layer::Modal` are not heard (Slint stops keys at a popup as well); a shortcut the dialog needs is declared on the dialog.
- **Time and timers in tests.** `Task::timer` and `after` do not fire by themselves in `settle()`; move the clock with `h.advance(ms)`. A mock that sleeps in a worker thread is the only delay that does not run on the application clock.
- **Pointer events are relative to the node.** A menu opened at the click as a child of the root needs the window position (`window_x`, `window_y` of the press).
- **A pulsing dot has no primitive, but needs none.** Give the node a `motion` token and flip its color or `scale` from a `Task::timer("pulse", 800 ms, Msg::Pulse)` that re-arms itself in `update`: the animator draws the fade between the two states, so a view is built once per flip and not per frame. Read `cx.still()` and show the first state when it is true. A turning arc is `spinner` or `Polyline::spinning`.
- **Images changed at run time get a new source name.** `SharedAssets::replace("page-7", image)` returns `page-7`, then `page-7#2`; draw the returned name, since the frame is incremental and an image under the same name is not redrawn. `Element::image` takes `Style::fit` (`MediaFit::Cover` for square-cropped thumbnails, `Contain` for the whole picture). Free pictures with `SharedAssets::remove`.
- **A keyboard shortcut like Ctrl plus `+`** arrives as `Key::Char('=')` on some layouts; match both.
- **Slint-specific tricks are not needed and do harm if copied.** Filler rectangles, width zeroing, off-screen `MaxTextMeasure` components, `u64` splits in models, `Flickable` content-height tricks for the keyboard (zelazo has `ViewCx::safe_area`, `pans_for_keyboard`, `reveals_focus`), `if` versus `visible` choices.
- **`view` is rebuilt whole on a change.** It is cheap to write and to read, but an expensive view (thousands of nodes) needs `ViewCx::memo(key, deps, ..)` around parts that rarely change, `virtual_list` for rows, and keys built with `NodeKey::joined`/`formatted` instead of `format!`. See `results/PERFORMANCE_ANALYSIS.md`.
- **Everything a port copies exactly, it copies together with the bugs.** The Cedinia audit found them after the pictures matched (below).

## The look

A port judged by what the user sees (Krokiet) treats the theme as a file of the original's numbers:

- One theme TOML for each of the original's looks (`krokiet.toml`: dark and light, `[type.body]`, `[radius]`), the original's palette as named tokens in a `tokens.rs`, and an application widget crate on top of the primitives (button, combo, table, menus, icons). Std widgets of `zelazo-widgets` are the quick start; a 1:1 look replaces them.
- Fonts: the Slint application may draw another family than the test machine of the port (Slint drew Nimbus Sans, the port Noto Sans; Cedinia lines end a few pixels apart). Compare with the same font file on both sides. A SemiBold file that names itself a family of its own never gave Slint weight 600 (it drew regular text); a fontconfig rule makes the Slint side bold, or leave both sides as they are.
- Text weight: Slint's glyphs are lighter than zelazo's default in a dark theme; `text_coverage = "linear"` (and `text_hinting = "off"` where needed) in the theme matched Krokiet's ink within 1%. `Style::text_shift(px)` moves a baseline, `text_advances = "pixel"` and `TextOverflow::Visible` reproduce another toolkit's boxes (`BEST_PRACTICES.md`).
- Translucent fills of Slint widgets (combo, slider, menu rows) compose over the dialog color; take the composed color into the theme, not the alpha.
- zelazo draws a focus ring only for keyboard focus; `focus_ring_width = 0` in the theme turns it off where the original's widgets show none (the Krokiet port does it to match its gallery).
- Scroll bars, popup borders (painted over the content in Slint) and disabled colors (a dark border in the light theme) are what the comparison pages find; the list is in `krokiet_zelazo/docs/COMPARISON.md`.

## Missing features and workarounds

| Slint feature | In zelazo | Workaround |
|---|---|---|
| `.slint` DSL, designer, live preview of the DSL | No DSL (a DSL as another IR source is possible later, decision 3) | `just dev` hot reload, `--screen ID --png`, theme live reload |
| Native menu bar, system palette as values | `menu_bar` is drawn by the app; `ViewCx` has the scheme only | `Os::current()`, `Task::follow_system_theme` |
| `StyledText` (selectable rich text) | `rich_text` flows words as nodes: no selection across words | none yet (`TODO.md`) |
| `Image.image-fit` | `Style::fit` on `Element::image` and `Element::video` (`Fill`, `Contain`, `Cover`) | - |
| Window icon, application id (desktop file), minimum window size, start position | `WindowOptions::{icon (WindowIcon::new(rgba, w, h)), app_id, min_size, position, monitor (index)}` (Wayland `app_id`, X11 class; Wayland ignores `position`) | a tray icon is missing; `on_close` gets the size, place and maximized state to save (`WindowPlacement`) |
| Dragging files out of the window | `Task::start_file_drag` on X11; `DragOutcome::Unsupported` elsewhere (`EXTERNAL_DEPS.md` WI-12) | file clipboard (`Task::copy_files_to_clipboard`, `Task::cut_files_to_clipboard`) |
| `Flickable` overshoot | `drag_scrolls_elastic` and kinetic glide exist | |
| Platform file chooser | `FileDialog` (zenity, kdialog, `file-portal` feature, `powershell.exe` on Windows, a directory chooser on Android through `jni-high`) | the portal path was written without a real portal to test against (`TODO.md`, "Verify") |
| `@tr` plural forms | Fluent plural selectors work through `text_with` numbers | |
| Android (Slint Android backend) | `zelazo::android::run`, safe area, soft keyboard, Back as Escape | permissions, notifications, SAF picker through `jni-high` are on device-unverified paths (`TODO.md`) |
| macOS | not verified | |

## Recommended migration order

1. **Split the logic from the UI first, while Slint still runs** (`dcmki_viewer`: the UI-free library behind a `slint-ui` feature, commit before the port). Models, scans, settings, file actions and services take no Slint type. This is the step that makes the port a rewrite of screens only, and lets both frontends share the engine (`krokiet_zelazo` uses `czkawka_core` by path).
2. **Start the port as its own cargo workspace** next to the old one (`krokiet_zelazo` is excluded from the czkawka workspace: own `Cargo.lock`, `target/` and `justfile`) so it breaks neither the old build nor its CI. When the port wins, delete the Slint code (`dcmki_viewer`, `mykrut`: the old implementation stays reachable by a git commit).
3. **Add the safety seams before the screens:** a `--mock` mode that never touches the disk (decide runtime flag as in the Krokiet port or a cargo feature as in `BEST_PRACTICES.md` section 4), a registry of screen ids (`--screen ID --png FILE`), `justfile` with `run`, `run-mock`, `shot`, `lint`, `test`. Both ports and `mykrut` did these first because everything after depends on them. For a file manager a sandbox directory with redirected HOME and XDG replaces an in-memory mock (`mykrut`).
4. **Theme and tokens**, then the application widget crate (button, field, combo, table, menu, dialog frame, icons). Check them with a gallery page of every widget in every state (`krokiet_zelazo --gallery`, `tests/gallery.rs` sweeps it in both themes).
5. **State and messages of the whole application** with the screens as empty frames, then screen by screen, widest and most used first (the result list of Krokiet, the tool pages of Cedinia). Each screen: registry id, harness test, picture, comparison.
6. **Background work:** scans and file actions as `Task::stream` and `Task::run`, per-tool state so tools run at once, a stop flag, progress as messages.
7. **Dialogs, popups, menus, keyboard shortcuts, drag and drop.**
8. **Settings and persistence.** Keep the original's file format and keys when users have files (`krokiet_zelazo` reads and writes Krokiet's preset files, the window size included); store stable names, never option indexes (the Cedinia audit: reordering a list silently remapped saved choices).
9. **Translations** (reuse the `.ftl` files), **notifications, sounds, platform services.**
10. **The behavior audit** (next section), then the visual comparison to pixel level if the look must match.
11. **Remove Slint** from the manifest and the CI, move the old implementation out of the tree.

## Audit the behavior, not only the pictures

`cedinia_zelazo` matched the Slint screens to a few pixels and the later audit of the code still listed dozens of things the port did differently or not at all. Check these before declaring a port done (the full list is in `cedinia_zelazo/docs/TODO.md`):

- **Safety:** delete goes to the trash where Slint used `trash`, an "empty files" search must not widen what counts as empty, a scan with no folders must behave as the original did.
- **Defaults and options:** every default, option list, ordering and limit (big files count options, excluded items, cache sizes) read out of the `.slint` and the Rust glue, not from screenshots.
- **Gestures:** tap versus long press were inverted; row text composed of three lines with a size column was folded into one caption line.
- **Progress and stop:** a modal "Deleting files n / total" with Stop, the percent per stage, the foreground-only notification rule, a wake lock on Android during a scan.
- **Errors:** the original lists up to 10 `path - error` lines and "and N more"; the port showed the first error.
- **Strings:** English literals that never reached the catalog (use generated id constants so a missing id is a compile error, and `Catalog::missing()` plus the `pseudo` locale in a test).
- **Settings persistence:** text fields saved on every key or on Enter, stable names against indexes, whether the original's file is read.
- **Android:** back button, permission re-check on return (`App::window_changed`), safe area.

Write this as a table of the original's source locations and the port's status in the port's `docs/TODO.md` and delete rows as they close.

## Testing the port

The general method is in `BEST_PRACTICES.md` section 7 and `DEBUGGING.md`; what is specific to a port:

- **Logic first**, in plain unit tests on the state (`state.update(msg)`), since the Slint tests (if any) went through `i-slint-backend-testing` and properties.
- **The harness** (`zelazo::test::Harness::new(app).size(1100, 760)`): `click("key")`, `type_text`, `press_key`, `text("key")`, `rect`, `advance(ms)`, `assert_clean()`, `diagnostics()`. Every UI test also asserts there are no diagnostics (overflow, duplicate keys, missing glyphs). Examples: `krokiet_zelazo/tests/krokiet.rs`, `mykrut/app/src/tests.rs`.
- **Classes of bugs:** `Harness::explore(&Explore::new(seed).steps(200))` (a guided user), `monkey`, `sweep_poses` for hover, press, focus and disabled, every registry id without diagnostics and with a name on every clickable node, golden tree summaries (`UPDATE_GOLDEN=1`, as `mykrut` does). The explorer presses Delete and Backspace: mark destructive controls with `Element::destructive` and, for an application on real files, refuse paths outside the test directory in `cfg(test)`.
- **Screenshots:** `--screen ID --png file` without a window; look at every PNG after a visual change. Golden screenshots are refreshed only deliberately.
- **Against the Slint original** (`DEBUGGING.md`, "External reference"): the original needs a screenshot mode with the same screen ids, the same fixture data, the same fonts and the same window size (Krokiet renders its own screens with `KROKIET_SCREENSHOTS=<dir>`, Cedinia and the viewer under Xvfb with scripted clicks); both sets of PNGs go to data_storer in one request as two snapshots, with the theme as a filter, and the page shows pixel difference per screen. Fix the biggest differences first, look at the three-part image (reference, port, mask), and do not trust a percentage without looking. Fix the data on both sides first (a fixed scan duration, the same status lines) or every row differs by design.
- **Widgets in all states:** a gallery that draws the same cells in the original (the pointer moved over each cell, then the cell cropped out of the photo) and in zelazo (`shown_as`), compared cell by cell, finds state colors that no screen shows.
- **Slint-side quirks of the reference:** one pointer and one focus per window; hover is posed with a moved pointer, focus with Tab; the caret and selection are removed from both sides so the pictures are repeatable.

## Worked example: vcutter (Slint + libmpv to zelazo + imagia)

A small application (video cutter: a queue, a player with a timeline, segments, thumbnail grids, ffmpeg in the background) ported in one pass, with everything of `BEST_PRACTICES.md` (mock, screen registry, explorer, protocol, films, e2e). What came out of it and applies to the next port:

### Order that worked

1. **Move the logic out of the GUI first** into a crate with no GUI dependency: model, an editing type with every rule (`Project`), a `Backend` trait for the outside world (ffmpeg) with the real and a mock implementation. Slint code that held state in `Rc<RefCell<...>>`, `Weak` handles and `upgrade_in_event_loop` becomes one `Vcutter` struct, `Msg` and `update`; nothing is shared, so nothing is cloned into callbacks.
2. **Add the other outside seams as traits** (`Dialogs`, `Preview`), bundle them in `Services`, and choose real or mock once, at start. The mock of the player is a simulated clock publishing flat frames; the application clock moves it.
3. **A contract test** runs the same expectations against the mock and the real backend (a video that ffmpeg generates, `--ignored`). It found a mock that answered a thumbnail of a missing file.
4. Views as functions of the state, **keys as constants** in one module, then the registry of screen states, then the tests, then films and e2e. Run `--screen ID --png` from the first view on; the pictures find more than reading.

### Slint idiom to zelazo

| Slint | zelazo |
|---|---|
| `slint::Timer` repeating | `Task::timer(...)` that returns itself from `update` while it is needed (arm again in the handler, do not let it run for an unloaded video) |
| `upgrade_in_event_loop(move |ui| ...)` from a worker | `Task::run` for one result, `Task::stream(|sender| ...)` for progress (`sender.send(Msg)`, the closure's value is the last message) |
| a worker thread plus `Arc<AtomicBool>` to cancel | the same flag, kept in the state and cloned into the task; the worker checks it between items and still ends with a normal final message |
| `LineEdit` bound two-way to a property | a controlled `text_input`: an edit buffer in the state, `on_change` stores it, `on_submit` parses it; the project only ever sees a parsed value. Tests replace a value with `set_value` (typing appends) |
| a `Slider` for a position | a `Role::Slider` container with `State.value`; the pointer handlers give `x` and the node's width. A scrub bar that also shows ranges is flex "parts" with `grow` fractions (no percent insets), the markers are fixed-width children between parts |
| `ListView` with a model | `virtual_list` over a count and a builder; item keys `queue-item-N` and children `queue-item-N-remove`: avoid `-row-` in a key, it is read as a table row |
| `Image` from a `SharedPixelBuffer` | `SharedAssets::replace(...)`; it returns a source name that changes on every replace, so give that name to the `image` node and the picture is rebuilt, not cached |
| icons as `@image-url` SVG | `SvgAssets` over embedded files, a name constant per icon (`assets::icon::*`); a button with an icon is `.secondary()` and its accessible name is the tooltip text |
| `ComboBox`, `Dialog` | a modal `dialog(...)` built when the state asks for it; every modal needs a control that is enabled (the explorer reports `ModalWithoutExit` otherwise: a progress dialog needs a Cancel) |
| texts with `@tr` | Fluent files, `rust_constants` in `build.rs` for the ids, a pseudo locale in tests |

### The player: libmpv without a shared GL context

Slint's `RenderingNotifier` plus an OpenGL render API ties the player to the toolkit's GL context. Here mpv uses its **software render API** (`vo=libmpv`, `mpv_render_context_render` into a pooled RGBA buffer, alpha set to 255 afterwards because mpv writes `rgb0`) and the buffer is published as a `VideoFrame` to a `FrameSource` of the `Videos` hub. The view has `Element::video(key, source)`. Benefits: the same code on wgpu, CPU and in headless tests; no context to share. The safe `libmpv2` crate has no software API: use `libmpv2-sys` directly, keep every `unsafe` small with a SAFETY comment, and run the render on its own thread woken by the update callback. The preview trait calls never wait for the player; the position is the last value its status thread saw.

### Headless harness traps found

- **The inline executor runs tasks only on `settle()`** (or `pump`, `advance`). A click that starts a task shows nothing until then; give the tests one helper (`press`: click, `settle`, `take_video_frames`) and use it everywhere.
- **Published video frames and `take_video_frames()`**: a frame the decoder published is shown only when the harness takes it; helpers that move on without it could show a repaint mismatch (E-RENDER-003, "no command there changed") over the video node. The harness now makes the pending frame first and `advance` takes frames, as a window does every frame; still publish one frame when the preview is created, so a stream has a frame before its node is drawn.
- **Scroll on a custom control** needs a role that accepts it (W-APP-002): `Role::Slider` accepts `Scroll` now; a generic container does not.
- **A slider-like node needs `State.value`** (W-A11Y-003), and empty text with padding is W-LAYOUT-003: put the padding on a wrapper box.
- **Destructive controls** (`remove`, `delete`, `clear`) get `.destructive()` or the explorer warns.
- **Overlapping thin fills**: a new 2 px marker under an unchanged one at the same place gave a repaint mismatch; draw the one that changes last.
- **Protocol scenarios**: after an input that starts a task use `wait` with a `target`; the tree right after the click does not have the result yet.

### Things that got simpler

- The diagnostic trace, the stall detector and the `Rc<RefCell>` plumbing are not needed: the harness reports layout, accessibility and render problems, and the tests run the whole application without a window.
- One code path serves the window, a PNG of any screen state, a film, an e2e scenario and an agent over `--stdio`; the registry of states is the only list to keep.

## Further reading

- `BEST_PRACTICES.md` application structure, mock and real, screen registry, rules for agents.
- `DEBUGGING.md` driving and comparing screens, data_storer, external reference recipe.
- `COMPARISONS.md` feature matrix against egui, iced, gpui and Rune; the Slint compile times are in section 3.
- `TODO.md` what is still missing, including the Slint gaps above.
- `EXTERNAL_DEPS.md` pitfalls in dependencies.
