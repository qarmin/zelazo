# Migrating from egui to zelazo

For people and agents who move an egui / eframe application to zelazo: what maps to what, what has to change and what behaves differently. The last section says what maps from iced and Qt. How to build an application in general is in `BEST_PRACTICES.md`; `MIGRATION_FROM_SLINT.md` is the same guide for Slint.

## What changes in one paragraph

egui is immediate mode: one function draws a screen and changes state in the same pass, widgets return a `Response` (`clicked()`), identity is a hashed `Id`, per-widget state lives in `ctx.data` or in `Memory`, and the whole UI is rebuilt and redrawn every frame. zelazo is retained and Elm-style: the state is a struct that implements `zelazo_app::App`, `update(msg) -> Task<Msg>` is the only place that changes it, `view(cx) -> Element<Msg>` builds a tree from the state and changes nothing, a click is a message sent by `.on_press(Msg::X)` and not a return value, and frames are incremental (only changed nodes are laid out and drawn; an idle window draws nothing). Identity is a stable string key on each node that tests and agents address. The model is in `DECISIONS.md`; the comparison of how both draw a frame is in `COMPARISONS.md` ("Rendering: egui 0.37 and zelazo, side by side").

## Concept map

| egui | zelazo |
|---|---|
| `eframe::App::update(&mut self, ctx, frame)` drawing and logic together | `App::update(msg)` for logic, `App::view(cx)` for the tree; `view` has no `&mut self` |
| `if ui.button("Save").clicked() { save() }` | `button(cx, "save", "Save").on_press(Msg::Save)` and `Msg::Save => self.save()` in `update` |
| `ui.add(egui::TextEdit::singleline(&mut self.name))` | `text_input(cx, "name", "Name", self.name.clone()).build().on_input(Msg::Name)`; `update` stores the value and may refuse it; `char_limit` is `max_chars`, `horizontal_align` is `align`, `prefix` and `suffix` are on `input_group(cx, field)`; `with_text_menu(cx, field, Msg::TextMenu)` gives it cut, copy, paste and select all under the right button |
| `ui.checkbox(&mut b, ..)`, `ui.radio_value`, `Slider`, `DragValue`, `ComboBox` | `checkbox(..).on_toggle(f)` (`CheckState::Mixed` for `indeterminate`), `radio` / `radio_group`, `slider(..)` (`.vertical`, `.logarithmic`, `.fill`, `.thumb`), `range_slider(..)`, `drag_value(.., &state, &spec)` with `NumberState::apply` in `update` (`spin_box` has step buttons), `dropdown(..)` / `select_list`, `combo_box(..)` for a list searched by typing and for suggestions under a text field; every widget needs a key and sends a message |
| `Id::new(..)`, `ui.push_id`, `id.with(i)` | `NodeKey`: a constant or a function (`row_key(i)`), joined with `NodeKey::joined(base, suffix)`; unique in the window; a duplicate is a diagnostic, not two widgets clicking at once |
| `ctx.data_mut(\|d\| d.insert_temp(id, v))`, `Memory`, `CollapsingState` | A field of the application state. Scroll offset, caret and focus are in the framework's `UiStore` by key and are read with `ViewCx::scroll(key)` and `cx.focused()` |
| `ctx.request_repaint()`, `request_repaint_after` | Not needed: a message repaints, `Task::after`, `Task::timer` deliver time, animations (`motion`) wake the window only while they run; an animation that runs by itself reads `cx.still()` |
| `ui.horizontal`, `ui.vertical`, `Grid`, `Layout` | `row`, `column`, `grid` (flexbox and CSS grid through taffy), `.grow()`, `.fill()`, `.width(px)`, `.gap`, `.padding`; absolute rectangles with `Position::Absolute` for a pixel-exact design |
| `ui.allocate_rect`, `Painter`, `Shape`, `RichText`, `Galley` | There is no painter. Everything is nodes: containers with `Style` (`fill`, `border`, `radius`, `elevation`, gradients), `Element::polyline` / `Polyline` (lines, curves, check marks, with caps and dashes), `Element::image` and `SharedAssets` for bitmaps, `SvgSource` for icons, `rich_text`, `Style::text_*` for text. A custom GPU picture goes in through the video door (`WgpuPlanes`, `BEST_PRACTICES.md`) |
| `ScrollArea`, `show_rows` | A container with `overflow_y: Overflow::Scroll`; `virtual_list` for rows (1 million tested, rows of different heights with `RowHeights`, or `.measure_rows()` for wrapped text); kinetic drag with `.drag_scrolls(None)`; `stick_to_bottom` is `ViewCx::keep_at_end(key)` or `VirtualList::keep_at_end` |
| `egui_extras::Table`, `TableBuilder` | `table` with `TableState` (`Table::tree` with `TreeTableState` when the rows open and close, `Table::selects_cells` and `Table::edits_cells` for a grid of values, see [`BEST_PRACTICES.md`](BEST_PRACTICES.md) section 10), or a hand-made one on `virtual_list` |
| `egui_plot` | `line_chart` (`include_y` is `y_covers`, the axis formatters are `x_text` and `y_text`), `bar_chart`, `sparkline`, `Polyline` |
| `egui_dock`, `egui_tiles` | `dock` with `DockState`, `split_view` |
| `Window` with `resizable`, `collapsible`, `anchor` | `floating_windows` with `FloatingWindows` and `WindowOptions` (`anchor: Some(WindowAnchor { corner, margin })`) |
| `Resize` | `resizable(cx, key, size, content).limits(min, max).on_resize(f)`; the application keeps the size |
| `color_edit_button_*` | `color_button` with `ColorButtonState` (no alpha channel); `color_picker` is the same picker always open |
| `CollapsingHeader` | `collapsing(cx, key, title, open, toggle, body)`; the application keeps `open` |
| `Modal`, `Area` with `Order`, `popup_below_widget`, `ComboBox` popup | `dialog`, `dialog_with_width`, `context_menu`, `dropdown`; a node on a `Layer` (`Popup`, `Modal`, `Keyboard`, `Tooltip`, `Drag`) with `on_press_outside`; order is layer, then document order, and a click raises nothing by itself: `on_press_inside` tells a node of any press in it, which is how `floating_windows` raise theirs |
| `Response::hovered`, `drag_delta`, `interact(Sense)` | `on_hover`, `on_drag`, `on_drop`, `on_drag_cancel`, `carries` and `on_drag_over` (`dnd_drag_source`, `dnd_drop_zone`), `on_pointer_down`, `on_pointer_up`, `on_hold`, `on_double_press`, `on_context_menu`, `on_middle_press`, `on_nav_press`, `on_pointer_move`, `on_wheel`, `pressed_by` (`dragged_by(PointerButton::Middle)`), `on_slide`, `on_pinch` on any node; hover and pressed colors are the `-hover` and `-pressed` variants of theme tokens |
| `ctx.input(\|i\| i.key_pressed(..))`, `consume_shortcut` | `on_key`, `on_shortcut` (heard before the focused node), `on_key_up`, `on_text`; `Task::press_key`, `Task::type_text`, `Task::focus(key)`, `Task::blur` to drive it from `update` |
| `Visuals`, `Style`, `set_visuals`, `FontDefinitions` | A theme (TOML, `extends = "dark"`, tokens `color.x`, `-hover`, `-pressed`, `-disabled`, `-selected`, `[space]`, `[radius]`, `[type.*]`), `Task::set_theme`, `Task::follow_system_theme`; fonts are bundled Noto Sans and JetBrains Mono plus `TextEngine::add_font` and the `system-fonts` feature for fallback |
| `ctx.set_pixels_per_point` | `Task::set_zoom(0.5..=3.0)` for the whole application; HiDPI is automatic, units are logical |
| `TextureHandle`, `ctx.load_texture`, `egui::Image` | `SharedAssets::replace(name, Rgba8Image)` returns the source name to give `Element::image`; `Element::video` and `Videos` for streams with YUV frames and DMA-BUF |
| `ctx.copy_text`, `ViewportCommand::*`, `rfd` | `Task::copy_to_clipboard`, `Task::read_primary_selection`, `Task::set_title`, `Task::window(WindowRequest)` (size, place, maximized, full screen, on top, attention), `App::close_requested` for `CancelClose`, `App::on_close` with a `WindowPlacement` for `persist_window`, `FileDialog` / `Task::pick_files`, `Task::notify`, `Task::play_sound`, `App::windows` for several windows |
| `egui_kittest`, `egui::Context::run` in tests | `zelazo::test::Harness` (below); no AccessKit tree needed, the IR tree is the test surface |
| `egui_mcp`, a driver plugin on a socket | Built in: `--stdio`, `--mcp`, `--control`, `docs/PROTOCOL.md` |

## What must change

1. **Split drawing from state change.** The largest part of the work: in immediate mode the code that draws a screen also updates state on the side ("another row was chosen, so fill in the form"). Such a thing happens in `update`, or in a function called at its end. `view` only reads.
2. **A click is a message.** Where egui returned a bool, send a `Msg`. A form or dialog with messages of its own returns `Element<FormMsg>` and the screen maps it with `.map(Msg::Form)`.
3. **Time is a message.** `Task::after` or a named `Task::timer`; never `Instant::now()` in `update` or `view`, so that tests can move the clock.
4. **Background work sends messages.** `Task::run`, `Task::stream` or an `Inbox` instead of a shared `Mutex` read every frame; there is no `request_repaint`.
5. **Every node has a key and every control a name** (`.named(..)` or its text). The harness and the explorer refuse nameless controls.
6. **The look moves to a theme.** `Visuals` become tokens in a TOML file; custom `paint_*` helpers become small functions returning `Element`.

## Pitfalls: what behaves differently

- **Text wraps by default**, egui's labels in many layouts do not; every one-line label and cell needs `ellipsis()`, or `TextOverflow::Visible` when it should stick out of a short box, or you get `W-LAYOUT-003`.
- **Layout is not cursor based.** Rows, columns and what grows replace `add_space` and `available_width`; a design measured in pixels uses `Position::Absolute`. A `virtual_list` fills its parent, so give it a parent of the list's size.
- **Widget state is yours.** What egui's widgets kept in `Memory` (an open header, an open combo box) is a field of the state (`DropdownState`, `TableState`, `TreeState`); the framework keeps scroll, caret, selection and focus by key.
- **A click is a click** whatever the distance and time between press and release; egui drops one after a few pixels or a long hold.
- **A press takes focus from the field**, as in browsers; a key of an on-screen keyboard calls `keeps_focus()`.
- **A click never raises anything.** What lies on top is decided by the `Layer`, then by the order in the document.
- **Hand-written touch code goes away.** Kinetic scrolling (`drag_scrolls`), long press (`on_hold`), an on-screen keyboard (`Task::type_text`) and the safe area (`ViewCx::safe_area`) are in the framework.
- **A text field has a least width** of 20 characters; one put into a narrower box takes `.width_chars(0)`.
- **A duplicate key is a diagnostic**, not two widgets that answer at once.
- **An idle window builds nothing**, but a change builds the whole view: use `virtual_list` for rows and `ViewCx::memo` around large parts that rarely change.

## Recommended migration order

1. Move everything that is not drawing into crates that do not know egui (model, services, background work).
2. Give the egui application a way to show one screen with fixed data and save it as a picture; those are the reference images.
3. Start the zelazo application beside it: the theme from the egui palette, the application's own widgets, a gallery page of them in every state.
4. Port screen by screen, the most used first, each as state, `Msg`, `update`, `view`, a registry id and a test.
5. Replace the input machinery written for egui with the framework's.
6. Compare both until the differences left are intended, then remove egui.

## Checking the port

- **`egui_kittest` to the harness.** The harness clicks by key (`click("save")`), types, reads (`text("key")`, `state("key")`), moves the clock (`advance`) and asserts a clean frame (`assert_clean()`); a click on a disabled or covered node is an error. `Harness::explore` walks the application at random.
- **Pictures** are compared as in `DEBUGGING.md` ("External reference"). Most differences come from line height and baseline, wrapped text, fractional coordinates and the size icons are rasterized at. Text weight and line metrics are matched in the theme (`BEST_PRACTICES.md`, "Pixel-exact layout").

## Other toolkits

- **iced has the closest model.** `Message`, `Task`, `Subscription` and `Element<Message>` correspond to `Msg`, `Task<Msg>`, `Inbox` or `Task::timer` or `Task::stream`, and `Element<Msg>`; `.map(..)` is on both. What differs: every node needs a key, `container(..).style(closure)` becomes theme tokens, `operation::focus` becomes `Task::focus(key)`, and `on_focus`, `on_blur` and `cx.focused()` say where the focus is. Found while rebuilding the main screen of a chat client written with iced:
  - `pane_grid` is `dock`, `scrollable` over many rows is `virtual_list(..).measure_rows()` with `keep_at_end`, `rich_text` with links is `rich_text` with `Span::link`, `context_menu` of a row is `on_context_menu` with a menu in the state (`Table::hears_menu` in a table).
  - `Length::Fill` shrinks below its content, `grow: 1.0` does not: a column that fills and holds a scrolling list needs `min_size` 0 (`.takes_rest()` is `Length::Fill`), or the input field below the list leaves the window. This is the mistake to look for first (`--lint desktop`).
  - A name beside a wrapping text (a nick) needs a `max_size` and an ellipsis, or a long one squeezes the text to a letter a line.
- **A mail program (GTK, Qt or a web page)**, rebuilt with three panes:
  - The list of messages is `virtual_list(..).build_keyed_many` with `ListState` (selection, `items_moved`), its context menu `hears_menu(true)`; one, two or three panes come from `cx.window_size()` in `view`, no breakpoints to register.
  - Moving to trash with "Undo" is `Snackbars` with an action; marking as read after a while is `Task::timer` under one name, which the next message replaces.
  - `cx.viewport(key)` answers only for a node that scrolls, `cx.size(key)` for any.
- **A Git client**, rebuilt with a graph, a diff and staging:
  - The log is a `table` whose first cell holds the graph of its row as polylines: every row draws only the lines that cross it, so the graph scrolls with the rows and costs nothing out of sight. Lay the lanes out once, when the log is read.
  - A diff is a `virtual_list` of lines with `TextOverflow::Visible` and `row_width` from the longest one, line numbers held in place by `cx.scroll(key).x`, changed words as `TextSpan`s with a fill; hunks and lines have their heights in `RowHeights`. A commit of 250,000 lines scrolls without a pause; a line of 1 MB takes about a third of a second to shape the first time it is seen, then scrolls too.
  - Reading a commit is `Task::run(..).named("files")`, so while the user walks through the log with an arrow key only the answer of the last one counts.
- **A music player** (GTK or Qt), rebuilt from a phone's width to a wide window:
  - The clock of the track is `Task::timer` under one name, set again in the message it sends and cancelled by a pause; a tick redraws the time and the seek bar and nothing else.
  - Covers come from an `Assets` of the application (`SvgAssets::or(covers)`), decoded the first time they are drawn; the radius of the image node rounds them.
  - Three layouts (a bar with a queue beside, a mini player with a page of its own, a tiny window) are three functions over one state, chosen by `cx.window_size()`.
- **Qt / QML:** read the QML as the specification: sizes, colors and line metrics become theme tokens, anchors become flex containers or absolute rectangles, `Flickable` is `drag_scrolls`, signals are messages, `Q_PROPERTY` models are fields of the state.
- **gpui, Xilem, Dioxus:** `COMPARISONS.md` has a table of the programming models.
