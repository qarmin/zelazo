# egui / eframe 0.37 spike report

Facts only. Machine: 24 logical cores, NO GPU, Mesa llvmpipe (OpenGL, used by glow) and lavapipe (Vulkan, used by wgpu), Xvfb 1920x1200, window 1600x900 at scale 1.0. Other agents compiled and benchmarked on the same machine the whole time: load average before each run is in `tmp/bench.log` (gitignored; runs flagged below had load 9-22 before them, i.e. `-a` runs of `idle`, `video-1x1080p30`, `video-4x1080p30`, `video-9x1080p30`, `video-4x4k30`). Prefer the `-b` numbers (load 2-6 at start). `LP_NUM_THREADS` unset (llvmpipe/lavapipe use all cores, their CPU time is inside process CPU%). No real-GPU claims.

Build: `cargo build --release` in `spikes/egui` (eframe 0.37.0 with `wgpu` + `glow` + `x11`, egui_extras 0.37.0, ropey 1). Both renderers are compiled in, picked at run time with env `SPIKE_EGUI_RENDERER=glow` (default wgpu). Video upload path with `SPIKE_EGUI_VIDEO=set|naive|native` (default `set`), editor with `SPIKE_EGUI_EDITOR=stock|custom` (default `custom`). Run: `spikes/tools/run_scenario.sh spikes/egui <name> --scenario ... ` (see `tmp/bench.sh`, the exact matrix). Result files: `spikes/results/egui-*.json` and `.png`.

What `frame_cpu_ms` covers: the `App::ui()` call only (egui pass: layout and widgets, plus overlay). egui tessellation, the wgpu/GL submit and present are outside it. As a second number `notes.eframe_full_frame_cpu_ms` records eframe's own `frame.info().cpu_usage` of every frame (run + tessellate + paint submit, without present wait); llvmpipe/lavapipe raster work runs on their own threads and shows only in process CPU%.

## Deliverables

| item | file | state |
| --- | --- | --- |
| idle, video, list, editor, widgets via CLI | `src/*.rs` | done; `--backend cpu` exits 3 |
| widget table | `WIDGETS.md` | done (compiled + screenshots, `--features extra` for third-party) |
| AI testability | `TESTING.md`, `tests/ui.rs` | done (kittest + wgpu/lavapipe PNG, compare, query, tree dump, egui_mcp driven) |
| debuggability | `DEBUG.md`, `--debug-overlay` | done |
| live change | `LIVE.md` | done (subsecond via dx works) |

## Measurements (release, 10 s runs, wgpu unless stated; each config twice, both shown as a/b)

### idle (20 widgets, nothing animated)
`idle-a/b`: 9 frames in the whole run (startup: the window shows ~8 frames while winit/wgpu settle, then 0; the 9th is my own wake at the deadline), process CPU 3.4 / 3.7 % of one core (all of it startup), 144 MiB RSS, ui 0.26 ms mean. glow: 9 frames, 2.0 %, 115 MiB. egui blinks a text caret only while a `TextEdit` has focus (none focused here), so idle is truly ~0. With `--debug-overlay`: 28 frames, 9.7 %, then idle too. `Spinner` and `ProgressBar::animate` would keep it repainting (not used).

### video (RGBA8 frames from `spike_common::frames`, one `TextureHandle` / texture per stream, fps text overlay per tile)

Columns: process CPU % of one core / peak RSS MiB / presented-of-produced / `ui()` mean ms / eframe full-frame CPU mean ms (p95) / mean frame interval ms. Upload paths: `set` = `TextureHandle::set(ColorImage)` with one memcpy of the RGBA bytes into `Vec<Color32>` (the best the stock path allows); `native` = persistent `wgpu::Texture`, `queue.write_texture(bytes)` straight from the shared `Arc<[u8]>` each new frame, registered once with `Renderer::register_native_texture` and drawn with `painter.image` (no `ImageDelta`, no CPU copy, no conversion); `glow` = same code as `set`, eframe glow renderer.

| config | wgpu `set` a / b | wgpu `native` a / b | glow `set` a / b |
| --- | --- | --- | --- |
| 1 x 1080p30 | 220/246/99%/0.41/4.25 (3.6 b: 212%) | 208/230/99%/0.26/3.43; b 208%/0.31/4.11 | 156/199/100%/0.33/0.89; b 166%/0.29/0.84 |
| 4 x 1080p30 | 209/420/97%/3.25/9.40 (load 21); b 273%/-/99%/1.13/5.14 (p95 9.0) | 272/333/99%/1.07/4.46; b 282%/1.09/4.53 | 190/246/100%/4.98/7.49; b 191%/3.47/5.66 |
| 9 x 1080p30 | 233/607/97%/8.98/18.16 (load 9); b 276/596/98%/3.45/9.99 | 315/518/98%/2.71/6.26; b 313%/2.70/6.23 | 203/324/98%/19.0/27.7; b 183/339/88%/24.5/35.1 |
| 4 x 4k30 | 136/1093/49%/23.3/43.8 (load 19); b 203/1092/83%/14.5/28.0 | 264/839/95%/6.29/9.99; b 297/838/97%/5.21/8.68 | 167/646/58%/32.3/53.8; b 164/650/59%/32.0/53.1 |
| 1 x 4k60 | 300/585/97%/4.75/9.93; b 356/618/98%/2.27/6.93 | 438/524/98%/1.19/4.53; b 444/523/98%/1.08/4.28 | 344/473/99%/1.62/2.91; b 348/497/99%/1.59/2.84 |



- `LP_NUM_THREADS=4`, 4 x 1080p30: wgpu `set` 150 % CPU, full frame 5.37 ms (98 % presented); wgpu `native` 145 %, 4.37 ms (99 %); versus 273-282 % with all threads: llvmpipe/lavapipe use as many cores as they are given, a thread cap cuts CPU% but not presented fps at this load.
- With `--debug-overlay` 4 x 1080p30: 302 % CPU, ui 1.29 ms (the overlay re-tessellates the frame).
- Which renderer is cheaper: glow is cheaper for one stream and for 4k60 (e.g. 1 x 1080p30: 0.9 vs 3.6 ms full frame, 160 vs 210 % CPU; 1 x 4k60: 2.9 vs 6.9-9.9 ms), because egui-wgpu allocates a NEW GPU texture for every full-image `ImageDelta` (`update_texture` in egui-wgpu: `create_texture` when `pos` is None) while egui_glow does a texture sub-image upload. For many/large streams glow degrades much faster (9 x 1080p30: 27-35 ms frame, 88 % presented; 4 x 4k30: 53 ms, 58 % presented, i.e. it cannot sustain 30 fps) while wgpu `set` still presents 83-98 %. The wgpu `native` path is best everywhere above one stream: 4 x 4k30 sustains 95-97 % of 30 fps with ~9 ms full-frame CPU (vs 28-44 ms and 49-83 % for `set`), 9 x 1080p30 6.2 ms vs 10-18 ms. The default for all other scenarios is wgpu, as asked.
- Delta of the custom path vs stock: ui() ms -60..-75 %, full-frame CPU -55..-70 % (4 x 1080p30 5.1 -> 4.5 b/b, 9 x 1080p30 10.0 -> 6.2, 4 x 4k30 28 -> 8.7), RSS -15..-25 %, but process CPU % is *higher* (lavapipe now does more of the work on its threads because the frame loop actually keeps up: 4 x 4k30 297 % vs 203 %). The shared `Arc<[u8]>` frames are uploaded directly; one copy remains inside wgpu's staging buffer (`write_texture`). Zero-copy sharing with the GPU (external memory / dma-buf import) is not offered by egui; with wgpu it needs `wgpu::hal` and per-backend code. A custom `egui_wgpu::CallbackTrait` paint callback would do the same upload in `prepare()` and draw with its own pipeline (needs WGSL + pipeline code); I used the registered native texture instead because it needs ~25 lines and keeps egui's pipeline.
- Texture format: egui-wgpu textures are `Rgba8Unorm` with premultiplied alpha; opaque video needs no conversion. YUV frames would need a shader (custom callback).
- Not measured: tearing/latency, real GPU upload bandwidth. On a real GPU `write_texture` is a PCIe/memory copy (4k60 = 2 GB/s) instead of llvmpipe's CPU copy, so absolute costs there will be much lower and the glow/wgpu ranking can change; here everything, including "GPU" work, is CPU.

### software CPU path (`--backend cpu`)
egui has no CPU backend; `spike-egui --backend cpu` prints that and exits 3. Tried the CPU rasterizer of `egui_software_backend`: the crates.io release 0.0.3 supports egui 0.34 only, the fork `hdrshot-egui-backend` 0.2.0 (MIT OR Apache-2.0, lib name `egui_software_backend`) is ported to 0.37. `experiments/soft` (own cargo project, `CARGO_TARGET_DIR=../../target-soft`): `egui::Context::run_ui` -> `tessellate` -> `EguiSoftwareRender::render` into a 1600x900 RGBA buffer, no GPU, no window (presenting would need winit + softbuffer, not done), single thread, load ~19 during the run (so inflated):

| scene | run_ui (incl. `ColorImage` convert + `set`) | tessellate | CPU rasterize |
| --- | --- | --- | --- |
| 41-widget form, static | 0.04 ms | 0.02 | 0.37-0.56 ms (it caches primitives and re-rasterizes only dirty tiles); first frame 10-12 ms |
| 1 x 1080p video tile | 1.2 ms | 0 | 2.4 ms |
| 4 x 1080p | 4.5 | 0 | 7.9 |
| 9 x 1080p | 10.2 | 0 | 16.8 |
| 1 x 4k | 8.5 | 0 | 11.8 |
| 4 x 4k | 22.7 | 0 | 34.2 (57 ms total, cannot do 30 fps single-threaded) |

Screenshots: `spikes/results/egui-soft.png`, `egui-soft-video.png`. Findings: UI looks right; 4 x 1080p30 costs ~12 ms of one core per frame (about 37 % of a core at 30 fps), far cheaper than lavapipe's ~200-280 %; it is a third-party fork of an experimental crate (version 0.0.x), user textures beyond egui-managed ones are marked TODO there, and the app glue (window, input, present) has to be written. A real software path inside eframe does not exist.

### list (1 000 000 rows, `egui_extras::TableBuilder`, `body.rows`, row 22 px, header, striped, chips, progress bars, scripted scroll 0..1..0, last 3 s idle)
`list-a/b`: scroll phase 417-419 frames (60 fps cap via `request_repaint_after(16 ms)`; interval mean 16.6 ms), `ui()` mean 0.76-0.78 ms, p95 0.95, max 3.5 ms; `idle_after`: 3 frames (settle), 0.4 ms; process CPU 230 %; RSS 153-154 MiB (rows are computed on the fly). glow: ui 0.78 ms, 203 % CPU, 123 MiB. With overlay 0.96 ms, 244 %.
Stretch goals done: sortable header (click, rebuild index of 1M rows with a key array: 86 ms for value sort, `list-sort`), filter text field (`name contains`, 1M rows scanned in 58 ms, `list-filter`), row selection (click, stored by row id). Drag-select not done. Frames that did the rebuild: max ui 59-89 ms (one frame hitch, synchronous).
Gotcha measured: scroll offsets are `f32`; the content is 22 M px, the last row's offset 20 872 982 px is above 2^24 = 16.7 M, so rows near the end are positioned with 2 px granularity (visible as jitter when scrolling slowly there). Fixing it means splitting the list into pages or an own scroll model.

### editor (5 MB `data::text`, ~100k lines, monospace, soft wrap off, scroll, typing 60 chars at 20/s into the middle of the document, idle)
Typing goes through the real input path: `Event::Text` per char injected in `App::raw_input_hook`, cursor placed in the middle, focus requested. Both variants applied all 60 characters (`chars_added_by_typing`). `load_ms` = time from process start (includes window and renderer creation, ~90 ms, and generating the text) to the end of the first frame showing the text.

Stock `TextEdit::multiline` in a `ScrollArea::both` (`SPIKE_EGUI_EDITOR=stock`; `code_editor()`, monospace; no line numbers):

| text | load_ms | scroll ui() mean | typing ui() mean / p95 | idle_after frames (3.9 s) | RSS |
| --- | --- | --- | --- | --- | --- |
| 100 kB | 113 | 0.04 ms | 0.2 / 0.8 ms | 22 | 167 MiB |
| 1 MB | 290 (first frame ui 201 ms) | 0.25 ms | 2.1 / 7.2 ms | 43 | 355 MiB |
| 5 MB | 960 (first frame ui 861 ms) | 5.0 ms | 51.6 / 93.9 ms (max 99; ~10-20 fps while typing) | 73 | 1210 MiB |

So the expected "chokes" did not happen in 0.37: 5 MB loads in under a second and scrolls at 60 fps (ui 5 ms), because the galley is laid out once and only visible rows are tessellated; the costs are memory (1.2 GiB, ~240 bytes per source byte) and per-keystroke relayout (50 ms at 5 MB, noticeable). Stock keeps repainting while focused (caret blink): 73 frames in the last 3.9 s at 5 MB, 4.4 ms each (~0.32 s of ui per idle 4 s; that is ~8 % of a core, which would be ~0 for the custom editor). The 100 kB and 1 MB runs had load ~10 at the end; the numbers are directional.

Custom virtualized editor (`src/editor/custom.rs`, ropey `Rope`, visible lines only drawn through `Painter::layout_no_wrap` + `galley()` with egui's own galley cache, line-number gutter, `ScrollArea::show_viewport` over a content rect of lines x max-columns, steady caret):

| text | load_ms | scroll ui() mean (p95) | typing ui() mean (p95) | idle_after frames | RSS |
| --- | --- | --- | --- | --- | --- |
| 100 kB | 97 | 0.15 (0.20) | 0.09 (0.15) | 20 | 147 MiB |
| 1 MB | 96 | 0.54 (0.68) | 0.12 (0.56) | 20 | 149 MiB |
| 5 MB (a/b) | 162 (load 17) / 97 | 0.94 / 0.70 (0.94) | 0.15 (0.61) | 28 / 18 | 156 / 153 MiB |

(`load_ms` ~97 ms at every size = window + renderer startup; the 5 MB text generation and rope build are inside it, i.e. well under 10 ms of rope build.) The idle_after frames are a decaying tail of repaints after typing (scroll animation), then 0. Typing frame rate stayed at ~160 fps in the typing phase (530 frames in ~3.2 s): something keeps requesting repaints while events arrive (probably `scroll_to_rect` animation plus 2-pass `request_repaint`), not investigated further. Compared with stock at 5 MB: -85 % ui time while scrolling, typing 0.15 vs 51.6 ms, RSS 153 vs 1210 MiB.
Features of the custom editor: caret and selection by mouse (click, drag, shift), keyboard (arrows, Home/End, Ctrl+Home/End, PageUp/Down, Ctrl+A), Backspace/Delete/Enter/Tab, copy/cut/paste (`Event::Copy/Cut/Paste`, `ctx.copy_text`), undo/redo (own op stack with coalescing, Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z), IME commit text (`ImeEvent::Commit`); NOT done: IME preedit display, word-wise movement (Ctrl+Left/Right), double/triple-click selection, selection across wide glyph alignment tests, horizontal virtualization (a 100k-char line will lay out in full), accessibility (the content is not in the AccessKit tree), syntax highlighting, find. Stock `TextEdit` has selection, undo, clipboard, IME (incl. preedit), word movement, AccessKit.
The `typed` text appears in the screenshots taken at 4 s only if the script has reached typing; check `chars_added_by_typing` in the JSON.

### widgets
`widgets`: 49 frames in 10 s (hover/menu animation during my screenshot), ui mean 0.29 ms; RSS 146 MiB. See `WIDGETS.md`.

## Compile / size / dependencies / licenses
- Clean release build: 63 s wall (9.9 CPU-minutes) on a loaded machine; dev test build with wgpu+kittest 35 s. The `target/` directory is 4.8 GiB after release + debug + test + `--features extra` + `inspection` + hot builds (debug 1.6 GiB alone after the first release build), `target-soft` 284 MiB. Release binary 29-32 MB (wgpu + glow + fonts).
- `grep -c '^name =' Cargo.lock` = 471 (includes dev-dependencies, kittest/wgpu, and the optional `extra`/`hot` dependencies); `cargo tree -e normal --prefix none | sort -u | wc -l` = 320 for the default build.
- Licenses of the default normal tree: MIT, Apache-2.0, MIT OR Apache-2.0, Zlib, ISC, BSD-2/3-Clause, Unlicense OR MIT, `Apache-2.0 WITH LLVM-exception`, `(MIT OR Apache-2.0) AND Unicode-3.0`. Unusual: `epaint_default_fonts` = `(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0` (fonts, drop with `default_fonts` off); `self_cell 1.x` is `Apache-2.0 OR GPL-2.0-only` (pick Apache); `r-efi` has an LGPL option (pick MIT/Apache); egui_commonmark/egui_plot/egui_tiles/egui_ltreeview are MIT or MIT/Apache; `dioxus-*`/`subsecond`/`dx`: MIT/Apache. No GPL-only dependency was seen in the default tree.

## Strengths
- Tiny mental model, ~1500 lines for the whole spike including a virtualized editor; the 0.37 stock widget set is the largest of the toolkits I know (range slider, Scene, Modal, MenuBar, DragValue, TableBuilder).
- Idle really is idle (0 frames), repaint control is precise (`request_repaint_after`, `repaint_causes()` tells you why).
- Test story is good: kittest runs in 0.13 s, AccessKit queries by role/label, renders to PNG on lavapipe with no display, official `egui_inspection` + `egui_mcp` lets an AI click/type/screenshot a live window.
- Hot patching of UI code with subsecond works (~1 s) in a plain eframe app.
- Huge data is fine when virtualized: 1M-row table at 60 fps in 154 MiB; stock TextEdit survives 5 MB (slow typing, 1.2 GiB).
- A real CPU-only path exists through a third-party rasterizer (0.37-compatible fork).

## Weaknesses / surprises
- `TextureHandle::set` with wgpu allocates a new GPU texture per update; 4 x 4k30 does not hold 30 fps through it (49-83 % presented) and glow is worse for many streams; a custom native-texture path is needed (works, ~25 lines).
- No dirty-rect/partial repaint in stock eframe, no GPU timing, debug options only in debug builds.
- `f32` scroll offsets: 1M rows x 22 px is past the precision limit.
- Caret blink of a focused `TextEdit` keeps the app repainting (the stock editor is never idle while focused).
- Docs lag (0.37 renamed `show_inside`, `Id::new`, `Ui::id`, screenshot API, `egui_dock` still on 0.36), third-party widgets lag one release behind.
- Subsecond: changing a struct's layout while the app runs corrupts memory silently (LIVE.md).
- egui_kittest snapshot images depend on the rasterizer; tests that render must tolerate lavapipe vs GPU differences.
- Plain frame times under software rendering are dominated by llvmpipe, so the `ui()` numbers above are a lower bound of the real per-frame cost and process CPU% is the honest comparison number.

## Missing / not done
- Real GPU numbers (cannot be measured here). `--backend cpu` inside eframe (exit 3). Presenting the CPU rasterizer in a window. Drag-select in the list. IME preedit, word movement, wide-glyph correctness, accessibility in the custom editor. File dialog (`rfd`) and `egui_dock` not integrated (the latter incompatible). Zero-copy GPU import for video. GPU timestamp queries.

## Workarounds used
- Native wgpu texture for video; own virtualized editor; `ctx.graphics()` + `tessellate` for draw-call counts; owned `Id::unique` ids stored in state; screenshot callback to PNG via the `image` crate; no stock `Spinner` in idle.
