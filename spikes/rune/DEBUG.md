# Debuggability of Rune

What the framework offers (verified by reading the code and running it), what `--debug-overlay` in this spike adds, and what is missing.

## Built into Rune

| need | facility | verified |
|---|---|---|
| per-frame timing (CPU) | `App::on_frame_encoded(\|ev\| ..)`: per frame `outcome()` (`Drawn`, `Unchanged` = timer-only frame that drew nothing new, `Skipped`), `update_ms()` (events, poll, view, layout, paint), `encode_ms()` (uploads, prepare, draw, submit), `at()`, `started()`, `seq()` | yes, the spike's JSON uses it (`update_ms`, `encode_ms`, `frames_drawn`, `frames_unchanged_timer_only`) |
| phase breakdown | cargo feature `frame-profile` (`view`, `commit`, `layout`, `text`, `paint`, `apply`; wall and thread CPU), used by `examples/long_note`, `scroll_commits`, `pinch_bench`; `RUNE_COMMIT_BUDGET_MS=N` prints one line for any commit over N ms in any build: `commit took 14.2 ms ... view 9.0, layout 3.0 (text 1.0), apply 1.5; most in the view; committed for poll` | read; not run |
| headless summary | every `--snap/--script/--frames` run prints `frames at N fps, gpu init, first frame, frame cpu mean/p50/p95/max, N instances`, `animating frames / at-rest frames (the window draws none)`, `layout nodes`, `glyphs` | yes (`91 frames at 60 fps, gpu init 197.8 ms, first frame 432.60 ms, ... 235 instances`) |
| motion trace | `--trace run.jsonl` (+ `--trace-all`): per frame per keyed element presented rect/opacity/scale, springs, target; `--native --trace` records wall-clock CPU submit time in a real window; macOS also records present times (display link), Linux does not | headless read only |
| UI-thread watchdog / interaction latency | `RUNE_PERF=1` (or an OTLP collector on loopback): input-to-present time per interaction with phase split, UI-thread stack sampling while a frame runs long, histograms every 60 s sent as OpenTelemetry | read; needs a collector, not run |
| performance lints | debug builds only: a `virtualize` list that builds every row, a callback blocking the UI thread over 8 ms, `poll` claiming a change when nothing changed, a window that keeps drawing while idle, a view that commits on most frames of a scroll, with the source `file:line` of the handler (`#[track_caller]`) ; `RUNE_PERF_WARN=0` silences | read; the spike runs release |
| GPU info | `RUNE_GPU_LOG=1`, `rune::describe_gpu(device)`; `NativeSurface::set_observer` gives per-draw submit/complete time and, when asked, GPU render-pass timestamp queries | read; GPU time is not measurable here (llvmpipe) |
| app counters | `App::dev_stats(fn() -> String)` shown in the `--native --trace` summary; `procwatch` crate (memory footprint, counting allocator, CPU gauges, loopback JSON) | read |
| what was repainted | there is no dirty-rect repaint: a drawn frame re-encodes the whole scene into one instanced uber-quad draw call. The only skip is whole-frame: "same instance bytes and surface as last time, nothing drawn outside instances" means the present is skipped (`Unchanged`). A layer cache can reuse rasters of cached subtrees (`Runtime::layer_stats`). Instance count is printed by the headless summary | read |
| overlap / hit testing | `Runtime::elements()` and `--tree` list every element in paint order with `rect`, `target`, `visible` (the part its clips leave), `opacity`, `scale`, `hover`, `press`, `focused`, `inert`, `exiting`, `path`, `key`, `role`, `label`, `text`; `Tx::element_at(x, y, ..)` / `Runtime::element_at` returns the element a pointer would hit (with a `Pick` that can look through transparent ones); AccessKit tree via `Runtime::accessibility_json()` and AT-SPI on Linux | yes (tests, `--tree`) |
| inspector UI | none in the app window. The PLAN promised an inspector socket (query by role/key/text, source `file:line`, springs, timings); the README says "No AccessKit or inspector socket (the CLI flags stand in)". `App::playground` (Cmd/Ctrl+Shift+D) is an in-window storybook of scenes, not an element inspector. `rune-knobs` (Cmd+Shift+K) tunes named values and outlines the part of the window a knob group controls | read |
| layout bounds overlay | none in the framework | n/a |
| screenshots / video of a run | `--snap`, `--frames N --out dir`, `--strip`, `--video out.mp4` (ffmpeg), `--keys --pointer` keycap/pointer overlays for screencasts | yes (`--snap`) |

## `--debug-overlay` in this spike (`src/debug.rs`)

Shown top-left in every scenario (it is an `inert` overlay element, so it does not take clicks):

- frame ms graph: last 120 drawn frames, bar height = ms from `poll` start to frame submitted (`poll start .. encode end`), green < 16.7 ms, amber < 33.4, red above; plus mean and p95 over the window
- last `update` ms and `encode` ms (from `FrameEncoded`), frames drawn vs timer-only frames
- element count and how many text elements are visible (from `Runtime::elements()` in `on_frame_drawn`, sampled at 2 Hz because the call allocates a `Vec` of every element), and the constant "1 uber draw call per frame"
- magenta 1 px outlines around the visible rect of every keyed element (up to 600): the layout-bounds overlay Rune does not have, built from `ElementInfo::visible`

Costs and caveats: the overlay is refreshed from `poll` at 4 Hz, which re-runs the view each time, and the outlines come and go as rows scroll, so the elements enter and exit with presence transitions; with the overlay on, the list scenario's idle phase drew ~150 frames per second instead of 0 (`results/rune-list-debug-overlay.json`, `idle_after`). Use it for looking, not for measuring.

## Impossible without patching the toolkit

| wanted | why not | patch size |
|---|---|---|
| dirty rects / "what was repainted" | the renderer builds one instance buffer per frame and draws it with one draw call; there is no damage tracking, only the whole-frame "unchanged" skip | large: a damage tracker over scene nodes plus partial present (wgpu has no per-rect present on all backends); weeks |
| draw calls / vertices per frame | not exposed; the instance count only appears in the headless summary text | small: expose `Renderer`'s instance count through `FrameEncoded` (tens of lines) |
| GPU time | wgpu timestamp queries exist (`draw_timed`, `NativeSurface::set_observer`) but the window path does not wire them up for ordinary frames | medium: a few hundred lines to plumb timestamp queries and a readback ring into the window renderer |
| present timestamps on Linux | only macOS windows have display-link present times | large (needs `VK_GOOGLE_display_timing` or Wayland presentation-time) |
| inspector socket / source locations for nodes | planned in PLAN.md, not implemented | medium to large |
