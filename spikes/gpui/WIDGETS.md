# GPUI + gpui-component 0.11.0: widget inventory

Source: crate `gpui-component` 0.9.1 (+ `gpui-base` 0.9.1, the unstyled behaviour layer it re-exports, + `gpui-pre` 0.3.12 = Zed's `gpui` core snapshot); the spike now builds unchanged on 0.11.0 + `gpui-pre` 0.3.14, which add right-to-left layout, `Checkbox::indeterminate`, `NumberInput` steppers, an input suggestion list and jiff instead of chrono in Calendar/DatePicker, not re-inventoried. All Apache-2.0. The demo page is `--scenario widgets` (`src/widgets.rs`): 17 sections, all items marked "demo" below are on it and were seen rendering in `results/gpui-widgets-*.png`. Items marked "src" exist in the crate source (module/type found by reading it) but are not on the demo page, so are untested by me.

| widget | stock? | notes |
|---|---|---|
| button | stock (gpui-component) demo | variants primary/danger/outline/ghost, sizes, icon, loading, `ButtonGroup`, toggle, dropdown button |
| toggle / checkbox / radio | stock demo | `Checkbox`, `Radio`, `RadioGroup`, `Switch`, `Toggle`/`ToggleGroup` (base) |
| slider | stock demo | `Slider` + `SliderState`, horizontal/vertical, step, scale |
| range slider | stock demo | same `Slider` with `SliderValue::Range(a, b)`, two thumbs |
| spin / number input | stock demo | `NumberInput` (+/- buttons, step/min/max) over an `InputState` |
| text input | stock demo | `Input` + `InputState`: single line, rope based, undo, selection, clipboard, IME hooks |
| password | stock demo | `InputState::masked(true)` |
| text area | stock demo | `Textarea` + `TextareaState` (multi line, auto-grow rows) |
| code editor | stock demo (scenario `editor`) | `Editor` + `EditorState`: line numbers, soft-wrap on/off, folding, search, LSP hooks, tree-sitter highlighting behind cargo features (not enabled here) |
| combo / dropdown | stock demo | `Select` (searchable) and `Combobox` (src, multi-select/filter), `OtpInput` (src) |
| menu bar | stock src | `AppMenuBar` (in-window) plus `native_menu`; on Linux X11 there is no native menu bar, the in-window one is used |
| context menu | stock demo | `ContextMenuExt::context_menu(...)`, `PopupMenu` with submenus, checks, icons, actions |
| dropdown menu | stock demo | `DropdownMenu` trait on any button |
| tooltip | stock demo | `.tooltip("..")` on buttons/switches, `Tooltip::new(..)`, `HoverCard` (src) |
| tabs | stock demo | `TabBar` + `Tab`: underline/pill/outline/segmented/folder variants, scrollable |
| tree view | stock demo | `TreeState` + `tree()`; `TreeItem` hierarchy with expand/collapse, keyboard nav; row rendering is yours (`ListItem`) |
| table (resizable columns) | stock demo | `DataTable` + `TableState` + `TableDelegate`: virtualized rows and columns, resizable/movable/sortable columns, fixed columns, row/cell selection, column groups, context menu, loading state |
| list | stock src | `List` + `ListDelegate` (virtualized, sections, search), also core `uniform_list` / `list` elements and `v_virtual_list` for variable sizes |
| split pane | stock demo | `h_resizable` / `v_resizable` + `resizable_panel`, drag handles, size limits |
| scroll area | stock | core `overflow_y_scroll()` + `Scrollbar`/`Scrollable` (overlay scrollbars) from gpui-component |
| dialog / modal | stock demo | `window.open_dialog`, `open_alert_dialog`, `Dialog` builder (title, footer, overlay close) |
| popup / popover | stock demo | `Popover` (anchor, arrow, trigger/content), `Sheet` (side drawer, src), `Notification` toasts (`window.push_notification`) demo |
| date picker | stock demo | `DatePicker` + `DatePickerState` (single/range, presets), `Calendar`, `TimeField` (src) |
| color picker | stock demo | `ColorPicker` / `ColorSelect` + `ColorPickerState` (palette + hex input) |
| file dialog | partly | core `cx.prompt_for_paths` / `prompt_for_new_path` (Linux: xdg-desktop-portal via `ashpd`); no in-app styled file browser. Not testable on this machine (no portal) |
| progress | stock demo | `Progress` (bar), `ProgressCircle` |
| spinner | stock demo | `Spinner` (animated, so it forces frames), `Skeleton` demo |
| image | stock | core `img()` (files, URIs, embedded, `Arc<RenderImage>`, GIF animation example) |
| svg | stock | core `svg()` element (resvg), icon set `IconName` (Lucide, ~embedded via `gpui-kit-assets`) |
| canvas / painter | stock | core `canvas(prepaint, paint)` + `PathBuilder`, `window.paint_quad/paint_path/paint_image`; custom `Element` trait |
| plot / chart | stock demo | `chart::{LineChart, BarChart, AreaChart, PieChart, RadarChart, CandlestickChart, SankeyChart}` + low-level `plot` module (scales, shapes, axes); demo shows Line and Bar |
| drag and drop | stock | core `.on_drag(..)`, `.on_drop(..)`, `.drag_over(..)`, `ExternalPaths` file drop (example `drag_drop.rs`); no widget, you wire it |
| docking | stock src | `dock::{DockArea, Panel, TabPanel}`: split + tabbed panels, drag tabs, serializable layout (`InvalidPanel` placeholders) |
| virtual keyboard | missing | core only signals `text_input_state_changed` / `TextInputStateChange` for platforms with an IME; no on-screen keyboard widget |
| rich text / markdown | stock src | `TextView::markdown(..)` / `TextView::html(..)` (selectable, code blocks with syntax highlighting if tree-sitter features enabled), `StyledText`/`StyledText::with_highlights` in core |
| label selection / copy | stock src | `Label` is not selectable; `TextView::selectable(true)` and `selectable_text` in gpui-base give selection + copy |
| accordion / collapsible | stock demo | `Accordion`, `Collapsible` |
| badge, tag, avatar, kbd, link, rating, breadcrumb, pagination, alert, separator, description list | stock demo | all on the demo page |
| stepper, carousel, sidebar, title bar, status bar, toolbar, form (`Form`/`Field`), settings pages, command palette (`command`), searchable list, questionnaire, shimmer, empty, group box | stock src | additional components present as modules |
| animation | stock | core `AnimationExt::with_animation`, springs (`spring.rs`), `reduce_motion` honouring |
| accessibility | stock | AccessKit roles/labels/states built in (used by the test API, see TESTING.md) |
