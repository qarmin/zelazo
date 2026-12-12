# Debuggability of egui 0.37

`spike-egui --debug-overlay` (src/overlay.rs) shows everything below that egui lets an app read. Screenshots: `spikes/results/egui-widgets-page-top.png` (overlay, release) and `spikes/results/egui-debug-options.png` (debug build with all debug options on).

| need | what egui offers | in the overlay |
| --- | --- | --- |
| per-frame timing | `App::ui` can be timed by the app; eframe stores the previous frame's total CPU time (run + tessellate + paint submit, minus present/vsync wait) in `frame.info().cpu_usage`; `ctx.input(|i| i.stable_dt)`; no GPU time | yes: ui ms (avg/max, 150-frame graph with a 16 ms line), previous-frame total CPU, frame interval and fps |
| frame / pass counters | `ctx.cumulative_frame_nr()`, `cumulative_pass_nr()` (a pass without a frame = a second pass from `request_discard` or the 2-pass `request_repaint`) | yes |
| why did this frame happen | `ctx.repaint_causes()` gives file:line + reason of the `request_repaint*` call (e.g. `screenshot.rs:14`) | yes (first cause). Input events are not listed as causes |
| what was drawn: draw calls, vertices | no API on `FullOutput` inside an app; but `ctx.graphics()` exposes all layers' `ClippedShape`s while building the UI and `ctx.tessellate()` can be called again | yes: shapes, draw calls (= clipped primitives, one per clip rect or texture change), vertices, indices, callbacks. Costs a clone + tessellate of the frame (~0.1-0.3 ms on the idle page, visible in the `idle-overlay` / `list-overlay` results) so numbers include that overhead only in the overlay's own timing |
| rects repainted this frame / dirty rects | NOT available. Stock eframe clears and redraws the whole window every frame; there is no damage tracking (the production port's partial-repaint patch is in `~/.claude/skills/egui-reference/performance.md`, 3 PRs) | no |
| what overlaps what / hit testing | debug options: `show_widget_hits` (rect and layer of all widgets under the pointer), `show_interactive_widgets`, `show_expand_width/height`, `show_unaligned` (pixel misalignment), `show_resize`, `show_focused_widget`, `debug_on_hover` (+ `Context::set_debug_on_hover`, hover shows the widget's rect, id, layer; `callstack` feature adds the creating call stack on hover with all modifiers) | yes as checkboxes. **Only in debug builds** (`#[cfg(debug_assertions)]` on `Style::debug`): the release binary shows "debug builds only" |
| layout bounds overlay | `show_expand_*`, `debug_painter()` (painter on a top layer, use to draw rects/labels anywhere), `ui.painter().debug_rect(..)`, `Ui::debug_paint_cursor()` | partly (options) |
| inspector | `ctx.inspection_ui(ui)` (style/ memory/ layer ids), `ctx.memory_ui(ui)` (areas, focus, interaction ids, popups), `ctx.texture_ui(ui)` (all textures with sizes and previews), `ctx.settings_ui` | yes: three toggles open them as windows |
| widget tree for tools | AccessKit tree through kittest or `egui_inspection` + `egui_mcp` (see TESTING.md); a visual inspector GUI is announced by upstream, not released | via MCP |
| paint statistics | `PaintStats::from_shapes` (epaint, bytes and counts per shape kind, used by the `egui_demo_app` backend panel) | not shown, same data as above |
| GPU vs CPU time | not available. egui-wgpu creates its render pass with `timestamp_writes: None` (renderer in `egui-wgpu/src/winit.rs` ~line 727), glow has no query. A patch: add a `QuerySet` + resolve/readback around the pass in `egui-wgpu::Painter::paint_and_update_textures` and expose the milliseconds, ~60-100 lines (needs the adapter feature `TIMESTAMP_QUERY`; llvmpipe/lavapipe support is unverified) | no |
| profiling of the app | `profiling` crate scopes already inside egui/eframe/egui-wgpu (`puffin`, `tracy`, `profile-with-*` features); `samply`/`perf` work as for any binary | not wired |
| logs | `RUST_LOG=egui=debug`, `WGPU_BACKEND`, `WGPU_VALIDATION=1`, `egui::warn_if_debug_build` (a red "debug build" label in debug builds) | n/a |

## What is impossible without patching egui/eframe

- Dirty rects / "what was repainted": needs damage tracking between frames (compare shapes, ~100-200 lines in `egui_wgpu` + `eframe::native`, done in the AP-600 production patch).
- GPU time per frame (see above).
- Exact vertex/draw-call numbers of the *real* frame as eframe submitted it (the overlay re-tessellates, so it excludes the overlay window itself and any shapes added after it): a hook `App::on_paint(&[ClippedPrimitive])` would be ~10 lines in eframe.
- Time spent in tessellation separately inside eframe (only the sum via `frame.info().cpu_usage`).

## Measured overhead of the overlay (release, wgpu, llvmpipe, 10 s, see REPORT.md)

idle: 28 frames vs 9 (the overlay window repaints while animating its first frames, own repaint causes), 9.7 % vs 3.5 % of one core; list scroll 1.0 ms vs 0.8 ms ui mean; video 4x1080p30: ui mean 1.29 ms (single run, load-dependent).
