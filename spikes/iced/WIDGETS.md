# iced 0.14 widget coverage

Demo page: `spike-iced --scenario widgets` (src/gallery.rs). "stock" = in `iced` / `iced_widget` 0.14 and used on the demo page; "stock (not on page)" = exists in the crate but I did not put it on the page. Third-party crates are listed from `cargo search` only (crate name, version, description): I did NOT compile or run any of them, so their quality and 0.14 compatibility are unverified (names containing 0.14 in their version are the ones that claim it).

| widget | status | notes |
|---|---|---|
| button | stock | styles primary/secondary/success/danger/text; no focus ring, not keyboard focusable by default |
| checkbox | stock | |
| toggle | stock | `toggler` |
| radio | stock | |
| slider | stock | f32/int ranges, horizontal and `vertical_slider` |
| range slider (two thumbs) | must write | or third-party (unverified) |
| spin / number input | must write | `iced_aw` (0.14.1 on crates.io) has a number input, unverified; the page uses two buttons + text |
| text input | stock | `on_input`, `on_submit`, `on_paste`; no focus/blur events (selector workaround, see iced-reference skill) |
| password | stock | `text_input(...).secure(true)` |
| text area | stock | `text_editor` (cosmic-text). No undo/redo, no line numbers, no virtualization: see REPORT.md editor numbers |
| combo / dropdown | stock | `pick_list` (fixed list) and `combo_box` (searchable) |
| menu bar | must write / third-party | `iced_aw` menu bar (unverified) |
| context menu | must write / third-party | page uses `mouse_area.on_right_press` + a conditionally shown container (not positioned at the cursor); `iced_aw` has a context menu (unverified) |
| tooltip | stock | |
| tabs | must write / third-party | page uses a button row; `iced_aw` tabs, `iced_draggable_tabs` (unverified) |
| tree view | must write | page: indented text rows. No stock tree, no third-party found by quick search |
| table (resizable columns) | stock (not resizable) / third-party | stock `table` (new in 0.14): fixed column widths, not virtualized; `iced_table`/`iced_table2` (0.14), `iced_grid` (virtualized grid with resizable columns and selection per its description), `oxiui-table` (unverified) |
| list | stock | `column` in `scrollable`; NOT virtualized. Own virtualized widget: src/list.rs (~200 lines, `advanced::Widget`) |
| virtual list | must write | done in this spike; `zhuge-ui-kit-iced` claims virtual bodies (unverified) |
| split pane | stock | `pane_grid`: split, drag-to-rearrange, resize, title bars |
| scroll area | stock | `scrollable` (wheel, bar, touch; no mouse drag-scrolling) |
| dialog / modal | must write (pattern) | page: `stack` + `opaque` + `mouse_area` backdrop; `iced_dialog` (0.14), `iced_aw` modal/card (unverified) |
| popup | stock overlays | pick_list / combo_box / tooltip menus are overlays; generic popup = `stack` or custom `Widget::overlay` |
| date picker | third-party | `iced_aw` date picker (unverified) |
| color picker | third-party | `iced_color_picker` (0.14), `iced_color_wheel`, `iced-color-triangle`, `iced_aw` (unverified) |
| file dialog | must write / external | no stock; use `rfd` (not iced specific) via a `Task` |
| progress | stock | `progress_bar` |
| spinner | must write / third-party | `iced_aw` spinner, or a `canvas` animation (needs a frame subscription) |
| image | stock | `image` feature; `Handle::from_rgba/from_bytes/from_path`, filter methods, rotation |
| svg | stock | `svg` feature (resvg); tint via style, ignores alpha (see skill notes) |
| canvas / painter | stock | `canvas` feature: Frame, Path, Stroke, Text, gradients, geometry caches |
| plot / chart | third-party / canvas | `iced_plot` (GPU plotting), `plotters-iced`/`plotters-iced2`, `iced_aksel`, `prism` (unverified); page draws a sine with `canvas` |
| drag & drop | must write / third-party | pane_grid has built-in pane drag; generic DnD: `iced_drop` (unverified). No OS file-drop widget, only `window::Event::FileDropped` events |
| docking | partial | `pane_grid` is a tiling manager (no tabs-in-pane, no floating); no dock crate verified |
| virtual keyboard | must write | none stock (see iced-reference skill) |
| rich text | stock | `rich_text` + `span` (colour, size, underline, links) |
| markdown | stock | `markdown` feature (`markdown::parse` / `view`, code blocks with `highlighter` feature) |
| label selection / copy | must write / third-party | stock `text` is not selectable; `iced_selection` (text selection for iced, unverified); `text_editor` can be used read-only-ish |
| QR code | stock | `qr_code` feature |
| grid / keyed column / responsive / sensor / float / lazy / themer | stock | all on the page except float and lazy (not on page) |
| shader (custom wgpu) | stock | `shader::Program` + persistent GPU state; wgpu only (draws nothing on tiny-skia) |
| video player | third-party | `iced_video_player` (GStreamer based, unverified) |
| terminal | third-party | `iced_term` |
| icons / fonts | third-party | `iced_fonts`, `iced_font_awesome` |
| toasts | third-party | `iced_toasts`, `iced_toaster` |
| node graph | third-party | `iced_nodegraph` |
| code editor | third-party | `iced_code`, `iced-code-editor`, `scrive-iced` (an `advanced::Widget` editor with gutter and selections), `typst-iced-editor` (unverified) |

Additional umbrella crates seen: `iced_aw` 0.14.1 ("Additional widgets for the Iced GUI framework"), `iced_rizzen` 0.14 (extra widgets), `iced-kit`, `iced-shadcn-v2`, `iced_material` (themes).
