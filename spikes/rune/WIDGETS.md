# Rune widget inventory

Source: `vendor/rune/crates/rune-kit` (rev 40504db3b7ba, branch `dev`; the spike now builds unchanged on `fca5ad7`, which adds among others `ColorPicker`, `Canvas`/`ZoomPan`, `Table::virtual_columns`/`frozen_columns` and column reorder, not re-inventoried), core `crates/rune`, and the live page `--scenario widgets` (`src/widgets.rs`: buttons, checkbox, switch, radio, text input, password, text area, select, segmented control, progress, spinner, loader, badge, card, list, accordion, collapsible, dialog from rune-kit; a custom slider; image, svg and canvas from core). "stock" = in rune or rune-kit; "stock (core)" = a primitive in the `rune` crate, not a ready widget. rune-kit follows the names/variants of `@opencode/ui` (a web component set), so its coverage is shaped by one product (a coding-agent chat app), not by a general widget list. There is no `WIDGETS.md` in the upstream repo; the kit README is the only index.

| widget | status | notes |
|---|---|---|
| button | stock | `Button`, 10 variants x 3 sizes x 5 states, `IconButton`, rolling-label variant |
| toggle / checkbox | stock | `Checkbox` (indeterminate too), `Switch` |
| radio | stock | `RadioGroup` / `RadioItem` |
| slider | must write | no slider in the kit; `form::slider` in this spike is ~25 lines (drag, role=slider, keyboard step, a11y value). `examples/settings` has the same hand-made one. `rune-knobs` has sliders but only for its dev panel |
| range slider | must write | same hand-made pattern with two knobs |
| spin / number input | must write | none. `TextInput` + two buttons; no numeric parsing or stepper in the kit |
| text input | stock | `TextInput` (single line, placeholder, leading icon, clear/copy button, invalid state, selection, undo/redo, IME, clipboard, spellcheck option) |
| password | stock | `TextInput::secure()` (bullets, no copy/undo/IME, macOS Secure Event Input; `revealed(true)` toggles) |
| text area | stock | `TextArea` (rows, auto_grow, max_height) and core `text_input`. String-backed; degrades badly beyond ~100 KB (see REPORT.md) |
| combo / dropdown | stock | `Select` (grouped, details), `Combobox` (filtering, keyboard, virtual rows), `PopupList` |
| menu bar | partial | window/native menus (`App::menu_item`, `MenuItem`, standard menus) are native on macOS only; on Linux/Windows the kit's dropdown `Menu` (checkbox/radio items, submenus) is the in-window substitute, no ready menu *bar* row |
| context menu | stock | `context_menu(key, trigger, point)` anchored to `on_secondary_press` |
| tooltip | stock | `Tooltip` (3 sizes), `El::help(..)` for plain hover help, `HoverCard` |
| tabs | stock | `shell::TabStrip` (pinned tabs, density, reorder, subtitles/avatar) and `SegmentedControl` |
| tree view | stock | `Tree`/`TreeModel`/`FileTree` (virtualized rows, filter, 50k files example) |
| table (resizable columns) | stock | `Table` over `virtual_rows`: sortable headers, drag-resize, multi-select, cursor, zebra. Cell content is private to the table (only text or an `El`), and it does not use `virtual_rows_version` (see REPORT.md list numbers) |
| list | stock | `List`/`ListItem` (searchable), `Sidebar::virtual_rows`, core `El::virtual_rows` |
| split pane | stock | `shell::SplitView` (sidebar + inspector with `PaneState`, drag to resize, collapse, double-click reset) - a fixed 2-3 pane shell, not a generic N-way splitter |
| scroll area | stock (core) | `.scroll(ScrollSpec)`, `.scroll_x()`, `.scroll_xy()`, sticky headers, `ScrollBar` overlay; momentum, Page keys |
| dialog / modal | stock | `Dialog`, `.modal()` layers, focus trap and restore |
| popup | stock | `Popover` (placement, flip, shift), `PopupList`, `Toast`/`ToastStack` |
| date picker | missing | nothing in kit or core |
| color picker | missing | nothing; Rune has OKLCH math (`rune::oklch`) to build one |
| file dialog | stock (core) | `Tx::open_file`, `save_file`, `open_folder` with `FileDialogOptions`; Linux uses the XDG desktop portal over zbus behind the `native-file-dialog` feature (not built here, needs a portal and a session bus); headless scripted dialogs for tests |
| progress | stock | `Progress` (bar, determinate/indeterminate, label), `ProgressCircle` |
| spinner | stock | `Spinner`, `Loader` |
| image | stock (core) | `rune::Pixels` (live RGBA), `ImageCache` (PNG/JPEG/GIF/WebP/BMP/ICO, optional AVIF), mipmapped, EXIF-upright, `ImageZoom`/`Preview` viewer |
| svg | stock (core) | `ImageCache::svg` via resvg (feature `svg`, default on), plus `icon(&Icon)` for small icon bodies drawn from the glyph atlas |
| canvas / painter | stock (core) | `canvas(Shape)`: strokes, ear-clipped fills, bezier `Path`, analytic shapes; per-frame changeable, no atlas. Not an immediate-mode painter with text/image primitives in one call, but every `El` can be positioned absolutely over it |
| plot / chart | missing | nothing; `canvas` + `Shape::stroke` is what this spike's page uses (a sine polyline) |
| drag & drop | stock (core) | `on_drag` gestures, row reorder (`shell::Reorder`), file drop in (`on_drop_files`), drag files out (`drag_out`, macOS/Windows), clipboard images |
| docking | missing | `SplitView` + `TabStrip` are the only pieces; no dock manager, floating panels or drag-to-dock |
| virtual keyboard | missing | none (only the OS IME bridge on desktop) |
| rich text / markdown | stock (feature-gated) | `Markdown` (feature `markdown`, optional `mermaid`), `rich(text, spans)`, rich `TextEdit::rich()` editor (marks, blocks, pills), `Diff` viewer, syntax highlighter crate |
| label selection / copy | stock (core) | `text(..).selectable(true)`, drag-select across labels, `select_all_text`, copy; selection is cleared per window |
| accordion / collapsible / card / badge / divider / keybind / toast | stock | extra kit pieces |
| table of key shortcuts | stock | `ShortcutRecorder`, `Chord` registry, global shortcuts (X11 and Wayland portal) |
| accessibility | stock | AccessKit tree for every component (`Runtime::accessibility_tree`, AT-SPI on Linux behind the default `accessibility` feature, golden tests in `rune-kit/tests/a11y`) |

Count: about 40 ready kit components (listed in `crates/rune-kit/README.md`: Button, IconButton, Switch, Checkbox, RadioGroup, TextInput, TextArea, TextField, Field, Select, Combobox, Popover, Menu, Tooltip, HoverCard, Toast(Region/Stack), Card, List, Accordion, Collapsible, Badge, Divider, Keybind, Spinner, Loader, Progress, ProgressCircle, SegmentedControl, Dialog, Table, Tree/FileTree, TabStrip, SplitView/Sidebar/Toolbar, ScrollBar, ImageZoom, ShortcutRecorder, Markdown, Diff, RollingText) plus the core primitives above. Theming is by `Kit` tokens; `Kit::neutral(dark)` is what this spike uses, `themes/opencode` is the shipped brand theme.
