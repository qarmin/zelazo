# Spike specification (identical for every toolkit)

Goal: learn each toolkit's real strengths and weaknesses for a permissively licensed (MIT/Apache), desktop-first, later multi-platform UI toolkit that must: compile and iterate fast, be testable by an AI (headless screenshots, comparison, simulated input, element queries), handle huge data (1M-row lists, multi-MB text editing), show many 1080p/4K streams cheaply, run on CPU when there is no GPU, offer a rich widget set, and be very debuggable (frame timings, what was repainted, what covers what).

This machine has NO GPU. GPU toolkits run on llvmpipe/lavapipe (software Vulkan/GL). So we measure "CPU path" fairly; real-GPU numbers are NOT obtainable here and must not be claimed.

## Layout of a spike

`spikes/<toolkit>/` is its own cargo project (own `target/`, NOT in a shared workspace), package and binary named `spike-<toolkit>`, edition 2024, depends on `spike-common = { path = "../common" }` (do not modify `common`; ask in your report if something is missing). Keep the code small, idiomatic, and uncommented except for non-obvious why. Use plain hyphens, never fancy dashes. Do not use clap or serde; `spike_common::Args::from_env()` parses the CLI.

Profiles (put in each Cargo.toml so numbers are comparable): `[profile.dev] debug = 0`, `[profile.dev.package."*"] opt-level = 1`, `[profile.release]` default (opt-level 3, no LTO). Global cargo config uses clang+mold already.

## CLI contract (all spikes)

`spike-<toolkit> --scenario idle|video|list|editor|widgets [--streams N] [--res 720|1080|4k] [--fps F] [--rows N] [--text-bytes N] [--duration-secs S] [--backend auto|gpu|cpu] [--debug-overlay] --out results/x.json`

The app opens one window of 1600x900 logical pixels at scale factor 1.0, runs the scripted scenario for `--duration-secs`, writes the JSON from `spike_common::Recorder`, and exits with code 0 by itself. `--backend cpu` forces the toolkit's CPU/software renderer if it has one (tiny-skia, vello_cpu, software GL via env is NOT a CPU backend, it is what `auto`/`gpu` use here) - if there is none, exit with code 3 and say so. Record the backend actually used with `rec.note("backend", ..)` and what `frame_begin/end` cover with `rec.note("frame_cpu_covers", ..)`.

## Scenarios

1. `idle`: static screen with ~20 assorted widgets (button, checkbox, slider, text input, label, progress, combo). Nothing animates. Expected: after the first frames the toolkit draws nothing and uses ~0 CPU. Report frames drawn and CPU%. No blinking caret allowed to count unless the toolkit forces it - note it.
2. `video`: a grid of `--streams` tiles (ceil(sqrt) columns) filling the window, each tile shows one `StreamHandle` (spike_common::frames; RGBA8 `--res`, `--fps`). Present the newest frame of each stream whenever its sequence number changed; call `rec.presented(i)` per new frame handed to the toolkit's texture/image API. Do not drop to a lower resolution before upload (the point is the upload+scale cost of full-size frames). Also show an fps text overlay. Run matrix to try: (1 stream 1080p30), (4 x 1080p30), (9 x 1080p30), (4 x 4k30), (1 x 4k60). Report presented/produced per stream, frame CPU ms, process CPU%. Note which upload API/path was used and whether any copy could be avoided (zero-copy, shared texture, PBO, etc.). If the toolkit has no good path (e.g. re-uploading an image handle each frame leaks or re-decodes), say so and show what you tried.
3. `list`: `--rows` rows (default 1,000,000) from `spike_common::data::row(i)`. Each row: index, name, value (right-aligned, 2 decimals), coloured status chip (label+rgb), progress bar. Header row with column titles. Virtualized (only visible rows built/drawn). Script: `scroll_fraction(t)` drives the scroll offset programmatically each frame (phase `scroll`), then 3 s of phase `idle_after`. Stretch goals (do them if cheap, otherwise report as missing): sortable header click, filter text field that filters the 1M rows, row selection, drag-select. Report frame times and memory.
4. `editor`: multi-line text editor on `spike_common::data::text(--text-bytes)` (default 5 MB, ~100k lines), monospace, line numbers if the toolkit's editor widget allows, showing text with soft wrap OFF. Script: phase `load` (time from start to first frame showing text, via `rec.note("load_ms", ..)`), phase `scroll` (programmatic scroll by `scroll_fraction`), phase `typing` (insert `TYPING_TEXT` at 20 chars/s into the middle of the document, through the toolkit's real input path or the nearest equivalent API), phase `idle_after`. Use the toolkit's stock editor widget first. If it chokes (egui TextEdit with 5 MB is expected to), record how bad (`--text-bytes` 100k, 1M, 5M) and then, if there is a reasonable way, build a virtualized custom editor on the toolkit's lower-level API and compare. Report whether selection, undo, IME, clipboard work.
5. `widgets`: the largest set of stock widgets the toolkit offers on one scrollable page. Report as `spikes/<toolkit>/WIDGETS.md` a table: widget | stock? (stock / third-party crate name / must write) | notes. Cover at least: button, toggle/checkbox/radio, slider, range slider, spin/number input, text input, password, text area, combo/dropdown, menu bar, context menu, tooltip, tabs, tree view, table (resizable columns), list, split pane, scroll area, dialog/modal, popup, date picker, color picker, file dialog, progress, spinner, image, svg, canvas/painter, plot/chart, drag&drop, docking, virtual keyboard, rich text/markdown, label selection/copy.

## Mandatory per-spike deliverables

1. Code for scenarios `idle`, `video`, `list`, `editor` + the `widgets` page, all via the CLI above.
2. Testability for AI (`spikes/<toolkit>/TESTING.md` + working code): a headless way to (a) render a named screen to PNG with no window server if the toolkit supports it (else under Xvfb), (b) compare two PNGs (use `spikes/tools/compare.sh` or the toolkit's own snapshot facility), (c) simulate a click and typing and assert on the result by widget label/role/id (kittest-style), (d) dump a UI element tree to text/JSON if possible. Include a `cargo test` that does all four on a small form, and say honestly what works under llvmpipe/Xvfb and what does not. Measure the time of one such test (warm).
3. Debuggability (`spikes/<toolkit>/DEBUG.md`): what the toolkit offers for - per-frame timing, what was repainted this frame (dirty rects / draw calls / vertices), seeing what overlaps what / hit-testing / inspector, layout bounds overlay, GPU vs CPU time. Implement `--debug-overlay` showing as much of this as the toolkit makes possible (frame ms graph, draw call/vertex counts, rects repainted if available). Say precisely what is impossible without patching the toolkit and how big the patch would be.
4. Live change in dev (`spikes/<toolkit>/LIVE.md`): try the best available hot-reload/live-edit mechanism usable only in dev builds (subsecond hot patching, toolkit's own hot reload, scripted/DSL file watching, etc.). Measure edit-to-visible latency, what kinds of edits survive (layout/colors/logic/new function), what breaks, and the setup cost. If nothing works, say what you tried.
5. `spikes/<toolkit>/REPORT.md`: facts only, measured numbers with the exact command, machine caveats, then a list of strengths, weaknesses, surprises, workarounds, missing features, plus the dependency count (`grep -c '^name =' Cargo.lock`) and license check of the direct dependency tree (`cargo tree -e normal --prefix none | sort -u` plus license of anything unusual; list any non-MIT/Apache/BSD/ISC/Zlib/MPL-like license you see).

## Measurement rules

- Runtime numbers: release build, `spikes/tools/run_scenario.sh spikes/<toolkit> <name> <args>` (Xvfb + llvmpipe), 10 s unless stated, run each configuration twice and keep both, `LP_NUM_THREADS` unset (so llvmpipe uses all cores; its CPU time is included in process CPU%). Also run the video 4x1080p30 case with `LP_NUM_THREADS=4` to show sensitivity. Never run two benchmarks at the same time (other spike agents are also compiling and using CPU; check `uptime` load and re-run a number if load was above ~8, and say what the load was).
- Compile numbers are measured later by the coordinator with `tools/compile_bench.sh`; do not report your own compile times as final, but do say if a clean build took more than a few minutes and how much disk `target/` used.
- Never claim real-GPU performance. Where the result would differ on a real GPU, say how and why (e.g. upload bandwidth vs llvmpipe being all CPU).
- Disk is tight (about 100 GB free for all spikes). Run `cargo clean` in your spike's `target/` when you are done only if told; otherwise just report `du -sh target`.
- Report failures honestly: a toolkit that cannot do something is a result, not a reason to hide it. Do not spend more than a few attempts on one blocker; record it and move on.
- Write results under `spikes/results/<toolkit>-*.json` (done automatically by run_scenario.sh) and the narrative in the REPORT.md files. Do not commit anything to git.

## Scenario `ui` (added 2026-11-14)

`--scenario ui --mode spot|full|progress|switch --kind label|button|checkbox|textedit|slider|combo|progress|switch|card --count N` (defaults: spot, button, 100). A page of `N` widgets of `kind` in a wrapping flow (a scroll area of 1600x900) under a header with a `frame N` label and a progress bar, redrawn continuously for `--duration-secs`:
- `spot`: only the header counter changes every frame.
- `full`: the text of every widget (`<kind> <i> f<frame>`) and the background color change every frame.
- `progress`: only the progress bar advances (`t * 0.5 % 1`).
- `switch`: every 0.5 s the page flips between `kind` and labels; the frame after a flip is the recorder phase `after_switch`, the others `steady`.
The text of a widget is `spike_common::widget_text`, the page at a time `spike_common::page_at`. A toolkit without a stock widget of a kind says so in its notes and uses the closest one. Slint's spike runs `idle` and `ui` only (`spikes/slint`).

`--kind card` is the composite widget, the weak point of immediate mode toolkits (everything is laid out and painted again every frame, also what did not change): a framed card 210 px wide (fill `#<28+4*(i%8)>2a30`, 6 px padding, 4 px between rows) of eight elements: a 12x12 swatch (colored by the index) and the title (`widget_text`) in a row, a description label (`a short description of the card`), a row of a checkbox `on` (checked for even indexes) and a button `open`, and a progress bar of 190 px at `(i % 10) / 10`. Seven cards fill a row of the 1600 px window. The scenarios `card_spot_500`, `card_spot_2000` (16 000 elements) and `card_full_500` use it; in `spot` only the header counter changes, so what they measure is the cost of what did not change.


## What is committed

Only the code of the spikes and the `REPORT.md` of each one (its tables are the collected results). Raw measurements (`results/`, `results-gpu/`: json, csv, tsv, load logs), screenshots, build logs and test snapshots are generated by the runs, ignored by git and recreated by the scripts (`spikes/*/scripts`, `just benchmark_build`); the numbers worth keeping are copied into a `REPORT.md` or `docs/differences_performance.md`.
