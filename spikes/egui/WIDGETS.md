# egui 0.37 widget coverage

Demo page: `spike-egui --scenario widgets` (stock widgets, one scrollable page) and the same with `cargo build --release --features extra` (adds the third-party crates marked below). Verified by compiling and by a screenshot under Xvfb (`spikes/results/egui-widgets*.png`). "stock" = in the `egui` / `egui_extras` crates of 0.37.0.

| widget | stock? | notes |
| --- | --- | --- |
| button, small button, image button | stock | `Button`, atoms API (`Button::new(atoms)`) in 0.37 |
| toggle / checkbox / radio | stock | `toggle_value`, `Checkbox`, `radio_value` |
| slider | stock | `Slider`, log/step/clamping options, text box included |
| range slider | stock | `egui::RangeSlider` is new in 0.37 (two handles, `min_separation`) |
| spin / number input | stock | `DragValue` (drag to change, double click to type, prefix/suffix, ranges); no up/down arrow spin buttons |
| text input | stock | `TextEdit::singleline`, hint text, IME, selection, undo, clipboard |
| password | stock | `TextEdit::password(true)` |
| text area | stock | `TextEdit::multiline`; slow for MB-sized text (see REPORT.md) |
| combo / dropdown | stock | `ComboBox`; no type-ahead search |
| menu bar | stock | `egui::MenuBar::new().ui(ui, ..)` with `menu_button`, nested submenus |
| context menu | stock | `Response::context_menu` |
| tooltip | stock | `on_hover_text`, `on_hover_ui` |
| tabs | stock pieces | no `TabView`; `selectable_value` row is the usual tab bar. Closable/draggable tabs: `egui_tiles` (third-party, rerun) |
| tree view | stock (basic) / third-party | `CollapsingHeader` nests; real tree with selection/keyboard/drag: `egui_ltreeview` 0.10 (compiles against 0.37) |
| table (resizable columns) | stock (egui_extras) | `TableBuilder`, `Column::resizable`, virtualized `body.rows`, `heterogeneous_rows`, sticky header, striped, row click |
| list | stock | `ScrollArea::show_rows`, `selectable_label`; multi-select is yours |
| split pane | stock (partial) | `Panel::left/right/top/bottom().resizable(true).show(ui, ..)` inside any `Ui`; no generic two-pane splitter widget |
| scroll area | stock | `ScrollArea`, `show_viewport`, `show_rows`, programmatic offset, drag-to-scroll, `Scene` container for pan+zoom (new in 0.37) |
| dialog / modal | stock | `egui::Modal` (backdrop, Esc/click-outside closes), `Window` |
| popup | stock | `Popup::menu`, `Popup::from_response`, `Area` |
| date picker | stock (egui_extras, feature `datepicker`) | `DatePickerButton`; uses `jiff`; format string, week numbers |
| color picker | stock | `color_edit_button_srgba` and friends (HSVA, alpha) |
| file dialog | third-party (not added) | `rfd` 0.18 (MIT) is the usual one; native dialogs; not compiled here |
| progress | stock | `ProgressBar` (animate option forces repaints) |
| spinner | stock | `Spinner`; requests continuous repaint (the idle scenario omits it) |
| image | stock | `Image`, texture handles; file/http/svg/png loaders via `egui_extras::install_image_loaders` (features `image`, `svg`, `file`, `http`) |
| svg | stock (egui_extras, feature `svg`) | resvg rasterisation, cached per size |
| canvas / painter | stock | `Painter`, `allocate_painter`, `Shape` (lines, paths, meshes, bezier, text galleys), custom paint callbacks (wgpu/glow) |
| plot / chart | third-party | `egui_plot` 0.38 (MIT/Apache), compiles against 0.37; lines, bars, boxplot, legend, zoom/pan |
| drag & drop | stock | `dnd_drag_source`, `dnd_drop_zone`, `DragAndDrop` payload API; file drops via `RawInput::dropped_files` |
| docking | third-party | `egui_tiles` 0.18 (works with 0.37); `egui_dock` 0.21.1 still depends on egui 0.36 and does NOT compile with 0.37 |
| virtual keyboard | must write | nothing stock; the skeleton here injects `Event::Text` (see `~/.claude/skills/egui-reference`); the page has a 10-key demo |
| rich text / markdown | stock RichText / third-party markdown | `RichText`, `LayoutJob` (inline styles, colors, links); markdown: `egui_commonmark` 0.26 (compiles against 0.37); no HTML |
| label selection / copy | stock | `Label::selectable(true)` is the default; drag-select across labels, Ctrl+C |
| hyperlink | stock | `Hyperlink`, `hyperlink_to`, opens via the platform |
| grid / flex layout | stock / third-party | `Grid`, `horizontal_wrapped`, `Sides`; flexbox-like: `egui_flex` |
| context-sensitive undo / focus ring / a11y tree | stock | AccessKit tree built for all stock widgets (`WidgetInfo`) |

Not covered by any stock or checked third-party widget: native menus (macOS menu bar), native file/message dialogs without `rfd`, rich text *editing* (TextEdit is plain text), table cell editing (do it in the cell closure), data grid with frozen columns, code editor with syntax highlighting (`egui_extras::syntax_highlighting` feature `syntect` gives highlighting for a `LayoutJob`; no editing features beyond TextEdit).
