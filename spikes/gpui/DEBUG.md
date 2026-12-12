# Debuggability

`--debug-overlay` in the app draws a panel (top right of the window) and, when the binary is built with `--features devtools`, also GPUI's own overlay and optional inspector. Build:

```
cargo build --release --features devtools --target-dir target/devtools   # about 2 min extra, 2 GB extra
target/devtools/release/spike-gpui --scenario list --debug-overlay --duration-secs 10 --out /tmp/x.json
SPIKE_INSPECTOR=1 ...                                                   # also opens the gpui-component inspector pane
```

(`devtools` = `gpui/profiler` + `gpui/inspector` + `gpui/bench-support` + `gpui-component/inspector`. It is a separate build because the profiler adds per-frame bookkeeping; all benchmark numbers in REPORT.md come from the plain release build.)

## What the toolkit offers

| need | offered by | how I used / verified it |
|---|---|---|
| per-frame timing | `gpui/profiler` feature: `FrameTimingCollector::collect_unseen()` returns `FrameEvent::Draw(FrameTiming)` (draw start/end, `DrawPhases{request_layout, prepaint, paint}`, invalidation count, refresh interval) and `FrameEvent::Present(PresentTiming)` (present duration). `profiler::set_trace_enabled(true)` is required or no events are recorded. Window-level `Window::frame_duration_snapshot()` (HDR histograms: draw duration, dirty-to-present, present interval, frames on time/late/missed refreshes per refresh interval), `input_latency_snapshot()`, per-view timings (`ViewTiming`, 0.5 ms floor), task timings per thread (`profiler::get_all_timings`). | My panel shows last-frame draw ms with layout/prepaint/paint split and present ms. Example from the 1M-row list: `draw 4.01 ms (layout 0.36 prepaint 2.43 paint 0.79) invalidations 1`, `present 9.10 ms`. |
| built-in overlay | `Window::set_debug_frame_overlay_mode(DebugFrameOverlayMode::{Minimal, Full})` (profiler feature): painted straight into the scene (bypasses layout, so it does not cause frames): CUR / 1% / 10% / MAX draw ms, frame count. Zed toggles it with an action. | Works (screenshot checked). |
| what was repainted this frame | Not available as dirty rects: GPUI redraws the whole window scene every frame that is drawn; the wgpu renderer re-rasterizes the full scene. Partially: `AnyView::cached(style)` / `Entity::cached` reuses the previous frame's element subtree and paint range for views that were not `notify`-ed (`reuse_paint`), but the scene is still submitted whole. What you can see: the scene primitive counts of the last frame, via `Window::rendered_scene()` (needs `bench-support`) or `painted_quads()` / `painted_underlines()` (needs `test-support`): quads, shadows, paths, underlines, mono/subpixel/poly sprites, surfaces, each with bounds + content mask. | Panel line `last scene: quads 655 shadows 0 paths 0 underlines 0 mono 0 subpx 1212 poly 0 surfaces 0` (1M-row list while scrolling). Idle screen: quads 376, subpx 248. |
| draw calls / vertices | Not exposed. The wgpu renderer batches primitives by kind/texture; the number of `draw` calls is derivable from the scene (batch iterator) but no counter exists. Patch needed: count batches in `gpui_wgpu::WgpuRenderer::draw` (about 10-20 lines) and publish through the profiler; I did not do it. | scene primitive counts are the proxy. |
| GPU vs CPU time | CPU only. `PresentTiming` is the CPU time inside `present` (with lavapipe that includes software rasterization, because wgpu submit+present block); there are no GPU timestamp queries. Patch: add wgpu timestamp queries around the render pass (maybe 60-100 lines, needs `TIMESTAMP_QUERY` feature, which lavapipe may not offer). | |
| what overlaps what / hit testing | Inspector: `Window::toggle_inspector(cx)` (gpui `inspector` feature, or any debug build): pick mode highlights the hovered element, shows its element id path, source location (file:line where the element was constructed, `Location::caller`), and gpui-component's `DivInspector` edits the div's style as JSON live (key binding `ctrl-shift-i`, `cmd-alt-i` on macOS). Also `div().debug()` / `.debug_below()` (debug builds): draws a border and the element id on hover, ctrl-click jumps to source. Hitboxes are in `Window` (`hitbox.is_hovered`). | Inspector pane opens (screenshot checked, pick mode shown); I did not exercise picking or JSON edit. |
| layout bounds overlay | The inspector highlights bounds of the hovered element; there is no "show all bounds" switch except `debug_below()` on a root. `a11y` tree gives bounds of all semantic nodes (`Window::debug_a11y_tree_json()`), and `gpui_base::test_support::snapshots()` bounds of observed widgets. | |
| tracing / flamegraphs | functions are annotated with the `profiling` crate (`#[profiling::function]`); enabling `profiling/profile-with-tracy` (or puffin/optick) in the app's Cargo.toml turns them into Tracy zones. Not tried. | |
| env flags | `GPUI_LEAK_DETECTION=1` (entity leak detector, build time), `GPUI_RUN_UNTIL_PARKED_LOG=1` (test executor), `ZED_DEVICE_ID=<hex>` (force GPU), `ZED_FONTS_GAMMA`, `ZED_FONTS_GRAYSCALE_ENHANCED_CONTRAST`, `ZED_FONTS_SUBPIXEL_ENHANCED_CONTRAST` (glyph rendering), plus wgpu's own `WGPU_*`/`RUST_LOG` through the `log` facade (the app must install a logger; I did not). No `GPUI_*` frame-time flags besides these. | |
| invalidation | `cx.notify()` per view, `window.refresh()` / `cx.refresh_windows()` (whole window, ignores caching), `window.request_animation_frame()`, `on_next_frame`. `FrameTiming.invalidations` counts how many notifications caused the frame. | |

## Impossible without patching GPUI (estimates)
- Dirty rectangles / repaint regions: impossible; the renderer always redraws the full scene. A damage-tracking renderer would be a large change (hundreds of lines in `gpui_wgpu` + platform present with damage), I would not call it a patch.
- Draw-call and vertex counters: small patch (see table).
- GPU timestamps: small to medium patch, backend dependent.
