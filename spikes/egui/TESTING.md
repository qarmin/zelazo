# Testing egui for AI (egui_kittest 0.37, egui_mcp 0.3, eframe screenshot)

Everything below was run on this machine (no GPU, lavapipe/llvmpipe, Xvfb). Test file: `tests/ui.rs`, run with `cargo test` (dev profile, `egui_kittest` features `wgpu` + `snapshot`).

## What the test does (one small form: text field, checkbox, button, result label)

`form_click_type_assert_render_dump` in a single `Harness`:

| need | how | works here? |
| --- | --- | --- |
| (a) render a screen to PNG with no window server | `Harness::builder().wgpu()...` then `harness.render()` -> `RgbaImage`; uses wgpu with the lavapipe Vulkan adapter, no X11/Wayland needed | yes, no display at all |
| (b) compare two PNGs | `spikes/tools/compare.sh before.png after.png` (ImageMagick) called from the test; also kittest's own `harness.snapshot("form_after")` against `tests/snapshots/form_after.png` (dify diff, writes `.diff.png` / `.new.png` on failure, `UPDATE_SNAPSHOTS=1` rewrites baselines) | yes. identical images: `0 28600 0.0000%`; before/after typing: `1570 28600 5.4895%` |
| (c) click and type, assert by label / role | `harness.get_by_role(Role::TextInput).click()`, `.type_text("Ala")`, `get_by_label("I agree").click()`, `get_by_role_and_label(Role::Button, "Greet").click()`, `query_by_label(..)`; asserts on the app state and on the AccessKit tree | yes |
| (d) dump the element tree | walk `harness.root()` (`children()`, `accesskit_node().role()/label()/value()/toggled()/raw_bounds()`) and print an indented text tree, written to `tmp/form_tree.txt` | yes. `{:?}` on a node is one unreadable line, a 10-line recursive helper gives a readable dump |

Excerpt of the dump:

```
CheckBox label=Some("I agree") value=None toggled=Some(True) [8,31 57x20]
Button label=Some("Greet") ...                                  [8,54 49x20]
Label label=None value=Some("Hello Ala!") ...                   [8,77 55x15]
```

A second test (`checkbox_toggle_without_rendering`) uses `Harness::new_ui_state` with no renderer: pure logic and accessibility, no GPU.

## Timing (warm, this machine, other agents compiling, load 10-20)

- `cargo test` run, both tests: **0.13-0.16 s** (the render test alone 0.12 s including two wgpu/lavapipe renders and two `compare.sh` process spawns, one `snapshot()` compare).
- First `cargo test` after a change: compile of egui + wgpu + naga + image in the dev profile took 35 s (cold dependencies, 8 CPU-minutes of rustc), 0.5 s for an incremental edit of the test.

## Honest notes

- Works under llvmpipe/lavapipe: yes, the wgpu test renderer found the software Vulkan adapter without configuration. Snapshots rendered on lavapipe will differ from other machines' GPUs; kittest has per-OS thresholds (`SnapshotOptions::threshold`, `OsThreshold`) for that.
- kittest drives the `egui::Context` directly (no window, no eframe event loop), so it tests widgets, layout and AccessKit, not the eframe/winit/renderer integration. `Harness::new_eframe` / `spawn_eframe_app` exist for a real `eframe::App`.
- A widget is visible to queries only if it reports `WidgetInfo`; all stock widgets do, custom painted ones must call `response.widget_info(..)` (see `~/.claude/skills/egui-reference`). The virtualized editor in this spike is NOT in the tree as text (only the stock `TextEdit` exposes `TextInput` + value); nothing there is queryable.
- Text rendered into the snapshot comes from the bundled fonts, so it is deterministic across machines; only the rasterizer differs.

## The live-app route (egui_mcp)

For a real running window, not a harness: `eframe` feature `inspection` (here `cargo build --release --features inspection`) plus env `EGUI_INSPECTION=1` serves the official `egui_inspection` protocol on `127.0.0.1:5719`. `cargo install egui_mcp --version 0.3.0` (40 s build) gives `egui-mcp`, a stdio MCP server. I drove it with a Python JSON-RPC script (`tmp/mcp_drive.py`) against the idle scenario on Xvfb:

- tools: `attach {host, port}`, `status`, `widget_tree` (nested, filter by role/label_contains/value_contains/content_contains, ids, bounds, focused/disabled), `get_widget`, `click` (by id or locator, or `pos`), `drag`, `hover`, `press_key`, `type_text` (locator or id), `scroll`, `resize`, `screenshot` (PNG, base64 image content, returned in 0.09 s), `wait_for`, `batch`.
- measured: attach 0 ms, `widget_tree` 30 ms, click 20 ms, type_text 10 ms; typing `" typed via mcp"` into the TextInput id changed the app state (`"hello typed via mcp"` read back through `widget_tree`); `click label_contains "Button 0-0"` hit id 48104e69... at (46.9, 42.0).
- Pitfalls: a locator matching several nodes is an error (two text fields share a role, narrow with `id`/`value_contains`); argument names are strict (`label_contains`, not `label`); screenshots need a rendered frame, so an app that sleeps (idle ~0 frames) still answers because the plugin requests a repaint.
- Also available without MCP: `ViewportCommand::Screenshot(ScreenshotCallback)`; this spike's `--screenshot out.png` flag (needs a window server, i.e. Xvfb) saves the next frame as PNG and exits.

## Not possible / not done

- No real "render a screen to PNG without any window server" for the full eframe app (only for harness-hosted UIs).
- I did not build a per-screen registry or every-screen test; the layering advice is in `~/.claude/skills/egui-reference/architecture-testing.md`.
