# Migrating from Slint to zelazo

For people and agents who move an existing Slint application to zelazo: what maps to what, what has to change and what behaves differently. How to build an application in general (structure, mock and real, testing) is in `BEST_PRACTICES.md`. Another toolkit: `MIGRATION_FROM_EGUI.md`.

## What changes in one paragraph

Slint is a declarative DSL (`.slint`) with properties, bindings and callbacks, glued to Rust through generated code. zelazo has no DSL: the UI is Rust. State is one struct that implements `zelazo_app::App`, every user action is a `Msg` variant, `update(msg) -> Task<Msg>` is the only place that changes state, and `view(cx) -> Element<Msg>` builds the whole tree from the state. There are no bindings, no two-way properties, no `Weak` handles and no `invoke_from_event_loop`: background work is a `Task` or an `Inbox` that sends messages. Every node has a string key that tests, the control protocol and agents address (the counterpart of `accessible-label` and of Slint's element ids, but mandatory and stable). The model is described in `DECISIONS.md` and `ARCHITECTURE.md`.

What you get in exchange: no generated code and no 40 to 250 second UI compile (numbers in `COMPARISONS.md`), a UI an agent can drive and test without a window, deterministic screenshots, incremental frames, a license of MIT OR Apache-2.0, and the same code for desktop, a device and Android. What you lose: the `.slint` designer view and live preview of a DSL (zelazo has theme and node hot reload and `just dev`, see `DEBUGGING.md`), native-looking std-widget styles (fluent, material, cupertino: the themes here are zelazo's own and an application that wants the Slint look draws it with its own theme) and the compile-time check of the UI file.

## Concept map

Crate names are the ones of the `zelazo` facade (`zelazo::app`, `zelazo::widgets`, `zelazo::theme`, `zelazo::i18n`, `zelazo::test`); the standalone crates are `zelazo-app`, `zelazo-widgets` and so on.

### Structure, state and events

| Slint | zelazo |
|---|---|
| `.slint` file, `component`, `export component` | A Rust function returning `Element<Msg>`; a larger application keeps its own widgets in a crate of theirs |
| `export component MainWindow inherits Window` and `slint::include_modules!()` | `impl App for MyApp` (`zelazo_app::App`: `update`, `view`, `init`, `windows`, `window_view`, `window_changed`, `close_requested`, `on_close`) and `zelazo_shell::cli::Common` for the command line |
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
| `Rc<RefCell<..>>` shared state between callbacks, `Weak<MainWindow>` | Not needed: `update` owns `&mut self`; shared services are `Arc` handles inside the state |
| `Window` properties (`title`, `min-width`, `no-frame`, `scale-factor`) | `WindowOptions` (mode resizable, fixed, borderless, fullscreen), `Task::set_title`, `Task::set_zoom(0.5..=3.0)`, `ViewCx::window`, `App::window_changed` (size, scale, focus, maximized, full screen, hidden), `App::on_close`; `set_minimized`, `set_maximized`, `set_fullscreen`, `set_size`, `set_position` of `slint::Window` are `Task::window(WindowRequest)`, `on_close_requested` is `App::close_requested` |
| Several windows, `PopupWindow` as a window | `App::windows()` and `window_view(id, cx)`; a popup is a layer, not a window (below) |

### Background work and time

| Slint | zelazo |
|---|---|
| `std::thread::spawn` + `weak.upgrade_in_event_loop(\|ui\| ...)` | `Task::run(\|\| Msg::Done(result))` for one answer; the result arrives in `update` like a click |
| Channel and a progress thread | `Task::stream(\|sender\| { sender.send(Msg::Progress(n)); Msg::Done })`; `zelazo::app::Sender` is exported (`Inbox` and `Sender`) |
| Events with no end (a device, a watcher) | `Inbox<Msg>`: the thread gets a `Sender`, the window wakes by itself; `Harness::listen(&inbox)` in tests |
| `slint::Timer` (single shot or repeated) | `Task::after(duration, msg)` and `Task::timer(name, duration, msg)` (named, pausable, replaceable, cancellable); both are one-shot, a repeating timer re-arms itself in `update` |
| Generation counter against stale results | The same idea, in the message: a number or ticket in the `Msg` and a check in `update`; see "Day to day" in `BEST_PRACTICES.md` |
| Stop flag in an `Arc<AtomicBool>` | Unchanged: it belongs to the worker, the message only sets it |
| `spawn_local`, async | The core has no async runtime; `Task::run` takes a blocking closure, an application may start its own runtime inside it |
| Notification, sound, clipboard (separate crates) | `Task::notify`, `Task::play_sound`, `Task::copy_to_clipboard`, `Task::read_clipboard`, `Task::read_clipboard_data` (a copied picture as `image/png`) and `Task::copy_data_to_clipboard`, `Task::copy_files_to_clipboard`, `Task::start_file_drag` (files dragged out of the window, X11), `FileDialog` / `Task::pick_files`, `Task::share_text`, `Task::haptic`, `Task::open_url` (instead of the `open` crate) |
| `SystemTrayIcon` | `App::tray`, declared from the state, with the cargo feature `tray` |

### Lists and tables

| Slint | zelazo |
|---|---|
| `ListView` over `ModelRc<VecModel<T>>` | `virtual_list(cx, key, name, count, row_height).build(\|i\| row(i))`: a plain `Vec<T>` in the state and a row function; only the rows in view are nodes. Rows of different heights: `.row_heights(&RowHeights::new(..))`, built once and kept in the state, or `.measure_rows()` when the wrapped text decides |
| `GridView` | `virtual_grid`; cells that share the free width of a row, or with `.fixed_width()` keep theirs (a file manager); `build_many` with `ListState` when cells are selected |
| Images in `ListView` rows loaded lazily when a row shows (`Image` with `source` from a callback) | `.on_visible(\|rows\| Msg::Visible(rows))` on the built `virtual_list`: `update` starts a `Task` that decodes thumbnails for the new range only and answers with `Msg::Thumb(index, image)`, stored with `SharedAssets::replace`; keep an LRU of decoded pictures (about 256 KB each at 256 px) and evict by distance from the range. |
| `StandardListView` | `select_list` |
| `StandardTableView` | `table` with `TableState` (widths, sort, selection from the application, one `TableInput` per action; several rows with `Table::selects_many` and `TableState::chosen`; rows that are a tree with `Table::tree` and `TreeTableState`); a table that needs more is an application widget on `virtual_list` |
| `FilterModel`, `SortModel`, `MapModel` | Sort and filter in `update`, keep the index `Vec` the view reads; `ModelExt` chains disappear. A filter that runs on every key belongs in a `Task::run` with a generation number |
| The `u64` in a model trick, batching `set_vec` | Not needed: rows are Rust structs, a model is a `Vec` |
| `TreeView`-like custom lists | `tree_view` with `TreeState` |
| Large text, `TextEdit` with 50k lines | `code_editor` and `text_area`; the stock editors do not choke on size |

### Widgets (std-widgets)

| Slint | zelazo (`zelazo-widgets`) |
|---|---|
| `Button` (primary, enabled) | `button(cx, key, label).primary().disabled(b).on_press(msg)`; `.icon_only(icon)`, `.with_icon(icon)`; kinds `primary`, `secondary`, `ghost`, `danger` |
| `CheckBox`, `Switch` | `checkbox(cx, key, label, checked).on_toggle(f)` (`checked` also takes `CheckState::Mixed`), `switch(..)` |
| `ComboBox` | `dropdown(cx, key, name, &options, &DropdownState, width, on_input)` with `DropdownState::apply(input, &options)` in `update`, or `combo_box` where a long list is searched by typing; `dropdown_in_sections` and `ComboOptions::in_sections` put the options under titles |
| `LineEdit`, `TextEdit` | `text_input(cx, key, name, value).placeholder(..).build().on_input(f)` (at least `width_chars(20)` wide; `align`, `max_chars`), `text_area`; `input_group(cx, field)` for a prefix, a suffix, an icon or a clear button in the box of the field; the context menu Slint gives its fields is `with_text_menu(cx, field, Msg::TextMenu)` with one `text_menu` in the root of the window |
| `SpinBox`, `Slider` | `spin_box` (whole numbers), `drag_value` (fractional ones too), `slider(key, name, value, range)` (`.vertical(height)` for `orientation: vertical`), `range_slider` for two values |
| `ProgressIndicator`, `Spinner` | `progress_bar(key, name, 0.0..=1.0)`, `spinner`, `indeterminate_bar(key, name)` (a segment sliding along the bar on the window's clock) |
| `TabWidget` | `tabs(..)` (`.bar(map)` for a bar only, `.closable_bar`), `pager` |
| `GroupBox`, `Dialog` | `group_box`, `dialog(cx, key, title, body)`, `dialog_with_width`, `dialog_buttons` with `ButtonOrder` |
| `ScrollView`, `Flickable` | A container with `LayoutStyle::overflow_y: Overflow::Scroll`; `.drag_scrolls(None)` makes the mouse and touch drag it with kinetic glide; `ViewCx::scroll(key)` reads the offset, `scroll_to(request, y)` sets it, `ViewCx::scroll_place(key, name)` keeps a place for each content |
| `DatePicker`, `TimePicker` | `date_picker`, `time_picker`; also `color_picker`, `split_view`, `dock`, `drawer`, `menu_bar`, `snackbar`, `with_tooltip` |
| `Text` | `label`, `heading`, `muted`, `caption`, `link`, `rich_text` (cut with an ellipsis: `rich_text_with_overflow`), `selectable_text` (`StyledText`) or `Element::text` plus a `Style` with a typography token |
| `Image`, `@image-url`, `colorize` | `Element::image(key, source)` with `SharedAssets` for pictures that change at run time, SVG icons by `SvgSource::new(name, w, h)` (in the text color around them or `.colors()` for their own); `video` for streams; `nine-slice(...)` of `@image-url` is `MediaFit::Sliced` or `sliced_frame` |
| `Path`, `Rectangle`, `Rectangle { drop-shadow-* }` | `Element::polyline` and `Polyline`, `line_chart`, `bar_chart`; a container with `Style` (`fill`, `border`, `radius`, `elevation`, gradients) |
| `Palette`, `StyleMetrics` | Theme tokens: `cx.theme()`, `cx.space(Space::Md)`, `cx.controls()`, `cx.radius(..)` |

### Layout

| Slint | zelazo |
|---|---|
| `VerticalLayout`, `HorizontalLayout` | `column(cx, key, Space::Md, children)`, `row(..)`: flexbox through taffy |
| `GridLayout` | `grid(..)` (CSS grid through taffy) |
| `horizontal-stretch`, `preferred-width`, `min-width` | `.grow()`, `.takes_rest()`, `.width(px)`, `.fill()`, `LayoutStyle::{size, min_size, grow, shrink}`; `.margin`, `.padding`, `.gap`, `.align_self` |
| `x`, `y`, `width`, `height` of a `Rectangle` outside layouts (pixel-exact design) | `Position::Absolute` in a container: a small `at(rect)` helper that builds the `LayoutStyle`; mix absolute and flex freely (`BEST_PRACTICES.md`, "Pixel-exact layout") |
| `Rectangle` fills its parent when alone; an element without size is 0x0 | Flexbox rules: a container sizes to its content unless it grows; `Element::fill()` and `grow()` do what the Slint stretch did |
| `Text { overflow: elide; wrap: no-wrap }` | `Element::ellipsis()` or `Style::text_overflow(TextOverflow::Ellipsis)`; `EllipsisAfter(n)` for n lines; `Element::ellipsis_middle()` (`EllipsisMiddle`) keeps the start and the end; `Clip`, `Visible`; `BreakWords` wraps and breaks a word wider than the box, `Wrap` lets it stick out |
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
| Long press with a dead zone | `on_hold(\|hold\| ..)` (`Hold::Started` after 500 ms, `Repeat`, `Released`; a release after the hold is no click) |

### Look, translations, animation

| Slint | zelazo |
|---|---|
| `Palette.color-scheme`, `dark-mode`, a `ColorPalette` global with ternaries | A theme: TOML with `extends = "dark"`, tokens `color.x`, `-hover`, `-pressed`, `-disabled`, `-selected` variants, `[space]`, `[radius]`, `[type.*]`; `Task::set_theme`, `Task::follow_system_theme(light, dark)`. Tokens used from code are constants |
| `animate x { duration: 150ms }` | `Style` `motion` token (`motion.quick`, `motion.spring`) for colors, opacity, translate and scale, sampled without a view build; `default_motion` per theme; `ViewCx::still()` for animations that run by themselves |
| `@tr("..")` or a Fluent global with string properties | `zelazo_i18n::Catalog` (Fluent, fallback locale, `text`, `text_with(id, &[("n", Arg::from(3usize))])`, `missing()`), message ids as constants generated by `rust_constants` in `build.rs` so a wrong id does not compile, the `pseudo` locale for overflow hunting; numbers, dates and sorting by `zelazo_i18n::Locale` (feature `locale`); an application that already has `.ftl` files embeds them as they are |
| `accessible-role`, `accessible-label` | `Element::role`, `Element::named`; the `accessibility` feature adds AccessKit |
| Slint testing backend, `i-slint-backend-testing` | `zelazo::test::Harness` (below) |
| Skia, femtovg, software renderer | CPU reference renderer, wgpu, glow; same display list, the GPU verified against the CPU |
| Live preview, `slint-viewer` | `just dev` hot reload (restarts in the state it had), a theme file reloaded live, `--screen ID --png` for one state in about a second |

## What must change

1. **State leaves the UI.** Everything Slint kept in properties and globals (selection, open popup, text of a field) is a field of the state. Text fields are controlled: the widget sends `on_input`, `update` stores the value and may refuse it, and the field then shows what it had.
2. **No UI thread handle.** `Weak<MainWindow>`, `invoke_from_event_loop`, `Rc<RefCell<..>>` hubs and the code that registers callbacks go away; each callback becomes a `Msg` arm. `Msg` is `Clone + Debug + Send`, so the result of a worker is a message, not a closure.
3. **Every node gets a key**, a constant or built by one function shared by the view and the tests, unique in the window.
4. **The view is a pure function of the state.** It changes nothing and reads no clock; time is a message.
5. **Layout is flexbox, not Slint's constraint solver.** Port the structure (rows, columns, what grows), not the property expressions. For a design measured in pixels use absolute rectangles.
6. **Styling moves to a theme.** The `Palette` and the application's color globals become tokens in a TOML theme; no color or size literal in a screen.
7. **Texts are looked up by id** in a `Catalog`; ids generated as constants do not compile when wrong.
8. **`slint-build` goes away.** `zelazo` is one dependency with cargo features (`BEST_PRACTICES.md` section 2).

## Pitfalls: what behaves differently

- **Text wraps by default.** A long text in a row of a fixed height gives `W-LAYOUT-003`; mark every one-line label and cell `ellipsis()`, or `TextOverflow::Visible` when it should stick out of a short box.
- **Keys are global in the window.** A panel shown twice is built in `ViewCx::scoped(name, ..)`, which puts a prefix on its keys; elsewhere join them with `NodeKey::joined`. Never put `-row-` in a child key of a `virtual_list`, it is read as a row.
- **A press goes to every node under the point.** Put `on_press_outside` on the card itself and not on a backdrop under it; a menu button and its menu belong to one node, or the button's press closes the menu and the click opens it again.
- **Popups are layers, not windows.** Shortcuts of nodes under an open `Layer::Modal` are not heard; one the dialog needs is declared on the dialog.
- **Pointer events are relative to the node.** A menu opened at the click as a child of the root takes the position in the window (`window_x`, `window_y` of the press).
- **Images changed at run time get a new source name.** `SharedAssets::replace("page-7", image)` returns the name to draw (`page-7#2` the second time); an image under an unchanged name is not drawn again. Free pictures with `SharedAssets::remove`.
- **Timers are one-shot.** A repeating one re-arms itself in `update`, only as long as it is needed.
- **A pulsing or blinking element** is a node with a `motion` token whose color or `scale` a named timer flips, so the view is built once per flip and not per frame; `cx.still()` says when to leave it at rest. A turning arc is `spinner`.
- **A focus ring shows only for keyboard focus**; `focus_ring_width = 0` in the theme turns it off.
- **A shortcut like Ctrl and `+`** arrives as `Key::Char('=')` on some layouts; match both.
- **Tricks for Slint's layout and models do harm when copied:** filler rectangles, zeroed widths, off-screen text to measure (`ViewCx::text_width` measures), values split over model fields, content height changed for the soft keyboard (`ViewCx::safe_area`, `pans_for_keyboard`, `reveals_focus`).
- **`view` runs whole on a change.** Use `virtual_list` for rows and `ViewCx::memo` around large parts that rarely change.

## Missing features and workarounds

| Slint feature | In zelazo | Workaround |
|---|---|---|
| `.slint` DSL, designer, live preview of the DSL | No DSL | `just dev` hot reload, `--screen ID --png`, a theme reloaded live |
| Native menu bar, system palette as values | `menu_bar` is drawn by the application; `ViewCx` has the color scheme only | `Os::current()`, `Task::follow_system_theme` |
| Dragging files out of the window | `Task::start_file_drag` on X11 only (`EXTERNAL_DEPS.md` winit) | the file clipboard (`Task::copy_files_to_clipboard`) |
| Android | `zelazo::android::run`, safe area, soft keyboard, Back as Escape | permissions, notifications and the document picker are not verified on a device (`TODO.md`) |
| macOS | Not verified | |

## Recommended migration order

1. **Split the logic from the UI while Slint still runs.** Models, settings, services and background work take no Slint type. The port is then a rewrite of the screens only, and both frontends can use the same crates.
2. **Start the port beside the old application**, as a workspace of its own, so that neither breaks the build of the other.
3. **Put the seams in before the screens:** outside services behind traits with a mock, a registry of screens for `--screen ID --png FILE` (`BEST_PRACTICES.md`).
4. **Theme and widgets**, checked on a gallery page with every widget in every state.
5. **State and messages of the whole application** with the screens as empty frames, then screen by screen, the most used first, each with a registry id and a test.
6. **Background work, dialogs, menus, shortcuts, drag and drop.**
7. **Settings, translations, platform services.** Keep the file format users already have, and store stable names instead of indexes of options.
8. **Compare the behavior and the look** with the original (below), then remove Slint.

## Checking the port

- **Behavior, not only pictures.** Screens that look the same can still behave differently. Read these out of the original's code and tick them off: defaults and limits of every option, their order, gestures (tap, long press, double click), what a destructive action really does, progress and stop, how errors are listed, when settings are saved, what happens with nothing selected.
- **Tests** go through `zelazo::test::Harness` by key (`click`, `type_text`, `press_key`, `text`, `advance`) and end with `assert_clean()`; `Harness::explore` walks the application at random. A click that starts a task shows its result only after `settle()`, and timers fire only by `advance(ms)`.
- **Pictures** of both applications with the same data, fonts and window size are compared as in `DEBUGGING.md` ("External reference"). Text weight and line metrics of another toolkit are matched in the theme (`BEST_PRACTICES.md`, "Pixel-exact layout").

## Further reading

- `BEST_PRACTICES.md` structure of an application, mock and real, rules for agents.
- `DEBUGGING.md` driving and comparing screens.
- `COMPARISONS.md` the feature matrix.
- `TODO.md` what is still missing.
