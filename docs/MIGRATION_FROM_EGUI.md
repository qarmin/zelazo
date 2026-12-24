# Migrating from egui to zelazo

For people and agents who move an egui / eframe application to zelazo. The material is the port of a large touch device application (over 150 screens, about 92k lines in 28 crates in egui, redrawn pixel for pixel from a Qt original and then moved to zelazo, a separate repository), the lessons that `BEST_PRACTICES.md` sections 9 and 10 already record from it, and the egui notes of the `egui-reference` skill. No smaller egui application has been ported yet, so what follows is thinner for the "ordinary" case than `MIGRATION_FROM_SLINT.md`. The last section says what is known about iced and Qt.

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
| `ScrollArea`, `show_rows` | A container with `overflow_y: Overflow::Scroll`; `virtual_list` for rows (1 million tested, rows of different heights with `RowHeights`); kinetic drag with `.drag_scrolls(None)`; `stick_to_bottom` is `ViewCx::keep_at_end(key)` or `VirtualList::keep_at_end` |
| `egui_extras::Table`, `TableBuilder` | `table` with `TableState`, or a hand-made one on `virtual_list` |
| `egui_plot` | `line_chart`, `bar_chart`, `Polyline` |
| `egui_dock`, `egui_tiles` | `dock` with `DockState`, `split_view` |
| `Window` with `resizable`, `collapsible`, `anchor` | `floating_windows` with `FloatingWindows` and `WindowOptions` (`anchor: Some(WindowAnchor { corner, margin })`) |
| `Resize` | `resizable(cx, key, size, content).limits(min, max).on_resize(f)`; the application keeps the size |
| `color_edit_button_*` | `color_button` with `ColorButtonState` (no alpha channel); `color_picker` is the same picker always open |
| `CollapsingHeader` | `collapsing(cx, key, title, open, toggle, body)`; the application keeps `open` |
| `Modal`, `Area` with `Order`, `popup_below_widget`, `ComboBox` popup | `dialog`, `dialog_with_width`, `context_menu`, `dropdown`; a node on a `Layer` (`Popup`, `Modal`, `Keyboard`, `Tooltip`, `Drag`) with `on_press_outside`; order is layer, then document order, and a click never raises anything |
| `Response::hovered`, `drag_delta`, `interact(Sense)` | `on_hover`, `on_drag`, `on_drop`, `on_drag_cancel`, `carries` and `on_drag_over` (`dnd_drag_source`, `dnd_drop_zone`), `on_pointer_down`, `on_pointer_up`, `on_hold`, `on_double_press`, `on_context_menu`, `on_middle_press`, `on_nav_press`, `on_pointer_move`, `on_wheel`, `pressed_by` (`dragged_by(PointerButton::Middle)`), `on_slide`, `on_pinch` on any node; hover and pressed colors are the `-hover` and `-pressed` variants of theme tokens |
| `ctx.input(\|i\| i.key_pressed(..))`, `consume_shortcut` | `on_key`, `on_shortcut` (heard before the focused node), `on_key_up`, `on_text`; `Task::press_key`, `Task::type_text`, `Task::focus(key)`, `Task::blur` to drive it from `update` |
| `Visuals`, `Style`, `set_visuals`, `FontDefinitions` | A theme (TOML, `extends = "dark"`, tokens `color.x`, `-hover`, `-pressed`, `-disabled`, `-selected`, `[space]`, `[radius]`, `[type.*]`), `Task::set_theme`, `Task::follow_system_theme`; fonts are bundled Noto Sans and JetBrains Mono plus `TextEngine::add_font` and the `system-fonts` feature for fallback |
| `ctx.set_pixels_per_point` | `Task::set_zoom(0.5..=3.0)` for the whole application; HiDPI is automatic, units are logical |
| `TextureHandle`, `ctx.load_texture`, `egui::Image` | `SharedAssets::replace(name, Rgba8Image)` returns the source name to give `Element::image`; `Element::video` and `Videos` for streams with YUV frames and DMA-BUF |
| `ctx.copy_text`, `ViewportCommand::*`, `rfd` | `Task::copy_to_clipboard`, `Task::read_primary_selection`, `Task::set_title`, `Task::window(WindowRequest)` (size, place, maximized, full screen, on top, attention), `App::close_requested` for `CancelClose`, `App::on_close` with a `WindowPlacement` for `persist_window`, `FileDialog` / `Task::pick_files`, `Task::notify`, `Task::play_sound`, `App::windows` for several windows |
| `egui_kittest`, `egui::Context::run` in tests | `zelazo::test::Harness` (below); no AccessKit tree needed, the IR tree is the test surface |
| `egui_mcp`, a driver plugin on a socket | Built in: `--stdio`, `--mcp`, `--control`, `docs/PROTOCOL.md` |

## What must change

1. **Split drawing from state change.** The rule that cost the most in the device port: in immediate mode the code that draws a screen also updates state on the side ("another contact was chosen, so fill in the form"). In zelazo such a thing happens in `update`, or in a `follow_x(&mut self)` function called at the end of `update` and after every publication from the backend. `view` only reads.
2. **A click is a message.** Where egui returned a bool, send a `Msg`. A widget with its own small message type (a form, a dialog) returns `Element<FormMsg>` and the screen maps it with `.map(Msg::Form)`; its state has `update(msg) -> Option<Event>`.
3. **Time is a message.** `Task::after(500 ms, Msg::Due(n))` with a change number (debounce) or a named `Task::timer`; never `Instant::now()` in `update` or in `view`, so tests move the clock (`ui.advance(ms)`).
4. **Services behind one seam.** Screens read an `Arc<Snapshot>` and send `Intent`s; a runtime thread executes them, publishes a new snapshot and wakes the window through `Inbox`. This part of an egui port that already has it (the device port did) moves over unchanged: the model, services, mock and runtime crates do not know the toolkit and serve both GUIs at once through `path`. See `BEST_PRACTICES.md` section 9 for the layers, the screen group trait and the registry.
5. **Name and key everything.** Every node has a key; every clickable node a name (`.named(..)`) or a text. The harness and the explorer refuse nameless controls.
6. **Own the widget look in tokens.** egui's `Visuals` become a theme file; custom `paint_*` helpers become small functions returning `Element` with token colors.
7. **Process-wide state is no longer a hazard.** egui ports keep theme and textures in `ctx.data` because parallel kittest tests share a process; in zelazo the theme is in `ViewCx` and each `Harness` is independent. Do not introduce statics anyway.

## Pitfalls: what behaves differently

- **egui bugs the port met are mostly gone, and some were replaced by others.** `COMPARISONS.md` section 8.1 has the table: a click lost after more than 6 px of movement or 0.8 s of holding is a click in zelazo whatever the distance and time; an on-screen key takes focus from the field by default as in browsers, so a key of an application keyboard calls `keeps_focus()`; a click on an `Area` never raises it; a `RwLock` deadlock in `ctx.input` has no counterpart; duplicate ids give a diagnostic.
- **Text wraps by default.** egui labels do not (`truncate`/`wrap` are opt-in); every single-line label and cell in zelazo needs `ellipsis()` (or `TextOverflow::Visible` when the original let a line stick out of a short box), or you get `W-LAYOUT-003`.
- **Fonts differ.** egui measures text slightly differently than Qt or Chrome, and a design matched to egui's feathering and hinting keeps working: zelazo hints glyphs and, in a dark theme, lifts edges by `2c - c^2` as egui does. A design matched to another toolkit sets `text_hinting`, `text_coverage` and `text_advances` in the theme (`BEST_PRACTICES.md`, "Pixel-exact layout"). Line height decides the vertical position of text, so single-line and wrapped text may need two typography tokens per size.
- **A label in a box shorter than its line** (as Qt and egui paint one): `Style::text_overflow(TextOverflow::Visible)`; a baseline that must land on a pixel row: `Style::text_shift(px)`.
- **A text field placed at a fixed rectangle** (`map_node` setting its size, as a port keeping Qt rectangles does) still has its least width of `width_chars` (20 by default): a field narrower than 20 characters sticks out of its box with `W-LAYOUT-003`; take `.width_chars(0)`.
- **A finger on a text field inside a page that drags to scroll** (a Qt `Flickable` page) focuses it and places the caret only when it lifts as a tap, so a held press (`Pose::Pressed`, `Harness::press_down`) shows no focus; test focus looks with a click or `Pose::Focused`.
- **Layout is not cursor based.** A port keeping pixel rectangles uses absolute positioning for fixed panels and flex for lists. A `virtual_list` fills its parent: give it a parent of the list's size.
- **Widget state is yours.** egui's `CollapsingHeader`, `ComboBox` open state and text caret came with the widget. In zelazo the application keeps open flags and `DropdownState`/`TableState`/`TreeState`; the framework keeps scroll, caret, selection and focus by key.
- **A touch UI ported from Qt on egui had its own flick physics, long press and on-screen keyboard.** All three exist as framework features here (`drag_scrolls`, `on_hold`, `keeps_focus` with `Task::type_text`, `ViewCx::safe_area`); delete the hand-written versions instead of porting them, and keep your own constants only where the design needs other ones than the framework's (friction 1500 units/s^2, 10 unit start threshold, 500 ms hold; `on_hold_after` changes the hold).
- **`view` is rebuilt whole on a change.** Immediate mode did that every frame too, but here an expensive view (thousands of nodes) needs `ViewCx::memo` around parts that rarely change and `virtual_list` for rows.
- **The dev loop** is `just lint-noformat`, `--screen ID --png FILE` for one state and `just dev` (the window restarts in the state it had); see `DEBUGGING.md`.

## Recommended migration order

1. Move everything that is not drawing into crates that do not know egui (model, services, mocks, runtime), if it is not so yet. The device port had this, which is why both GUIs could live side by side.
2. Add a screen registry with `--screen ID` and `--png FILE` to the egui application if it has none, and take a baseline set of PNGs (`egui-reference` has `compare_visuals.py`). Those are the reference images of the port.
3. Create the zelazo workspace beside it (own `justfile`, `tmp/`), the theme from the egui palette as tokens, the widget crate on primitives, a gallery page of every widget in every state.
4. Port screen group by group in the order of use, each as: state, `Msg`, `update`, `view`, a registry id, a harness test over a fake backend, a picture compared with the egui baseline.
5. Replace the egui-specific input machinery (flick lists, on-screen keyboard, long press, popup stacking) with the framework's, then re-measure.
6. Run both side by side through `data_storer` with `peers` (`compare_visuals.py --dirs A B --implementations egui zelazo --rev <commit>`) until the differences are intended, then remove egui.

## Testing the port

- **egui_kittest to the harness.** kittest queries the AccessKit tree by role and label and `click()` is three passes; the zelazo harness clicks by key (`h.click("welcome-login")`), types (`type_text`), reads (`text("key")`, `state("key")`, `is_enabled`), moves the clock (`advance`) and asserts a clean frame (`assert_clean()`). A click on a disabled or covered node is an error, so a test does not check it by hand. The synchronous fake-backend pattern of the egui tests (`FakeBackend`, `take_sent()`, publish a snapshot, assert) maps one to one (`BEST_PRACTICES.md`, "Testing a screen without services").
- **The `every_screen` test** over the registry becomes the same loop with `h.diagnostics()` empty and a name on every clickable node; add `Harness::explore` and `monkey` for what the registry misses.
- **The visual comparison** is the recipe in `DEBUGGING.md` ("External reference"): same registry ids, a per-channel tolerance of 24 levels (it separates font rasterizers on glyph edges), up to 3% of pixels reads as identical, above 8% visible; to find a cause use the three-part image (reference, port, mask) and a magnified crop. Typical sources, in order of frequency: line height and baseline, wrapped text, fractional coordinates, the drawing order of border and fill, the raster size of SVG icons.
- **Check against the egui renderer's own artifacts:** egui text is bolder than Chrome's and a Qt look matched to it needs the coverage setting above; animated screens do not compare unless `still` is on (the registry runs with the clock frozen).

## Other toolkits (iced, Qt)

There is no port from iced to zelazo, and no separate guide: the only iced material here is the `iced-reference` skill's absolute-position experiment (a Slint / Qt design in iced), so this section only says what maps.

- **iced is the closest model.** `iced::application(boot, update, view)`, `Message`, `Task` and `Subscription` correspond to `App`, `Msg`, `Task<Msg>` and `Inbox` / `Task::timer` / `Task::stream`. `Element<Message>` becomes `Element<Msg>`, `.map(..)` exists on both, widgets are functions in both. Differences to expect: every zelazo node needs a key, `row!`/`column!` become `row`/`column` with a gap token, `container(..).style(closure)` becomes theme tokens, `Id` and `operation::focus` become `Task::focus(key)`, the `text_input` focus workaround (`selector::find(is_focused())`) is not needed (`Element::on_focus`, `on_blur`, `cx.focused()` exist), `mouse_area` drag filters are replaced by the framework's click rules, and `scrollable` that does not drag with the mouse is `drag_scrolls`. The absolute-position helper of the iced experiment is `Position::Absolute` here.
- **Qt / QML** is the original of the device port that went through egui. The QML spec (sizes, colors, line metrics) became theme tokens and `at(rect)` rectangles; Qt's `Flickable` is `drag_scrolls`, `TextInput` plus `InputPanel` is `text_input` plus nodes on `Layer::Keyboard`. Read the QML as the spec and compare to the original's PNGs (`DEBUGGING.md`).
- **Other toolkits (gpui, Xilem, Dioxus):** `COMPARISONS.md` has the programming-model table; no port exists, so nothing is claimed here.

## Further reading

- `BEST_PRACTICES.md` application structure (sections 9 and 10 are the egui port's lessons), mock and real, rules for agents.
- `DEBUGGING.md` driving and comparing screens, data_storer, the external reference recipe.
- `COMPARISONS.md` the side by side of the two renderers and the feature matrix.
- `MIGRATION_FROM_SLINT.md` the longer guide, most of whose sections on state, tasks, lists, popups, keys and testing apply unchanged.
