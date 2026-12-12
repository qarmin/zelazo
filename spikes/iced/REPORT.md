# iced 0.14 spike report

Facts only. Machine: AMD Ryzen 9 7900 (24 threads), 29 GB RAM, NO GPU. "gpu"/"auto" = wgpu 27 on Vulkan **llvmpipe** (software, all CPU, its threads are included in CPU%); "cpu" = tiny-skia. Runtime tests under Xvfb through `tools/run_scenario.sh`, release build, window 1600x900 scale 1.0, 10 s (editor 12 s), each configuration run twice (both runs kept in `spikes/results/iced-*.json`; `iced-*.load` has the system load average at the end of each run). **The machine was shared with other agents: load average at run end was 3-50 (typically 8-25, listed per run in the .load files), so absolute CPU%/latency numbers are noisy; CPU% of one core, 100% = one core.** No real-GPU claims: on a real GPU wgpu texture upload/scaling moves off the CPU and the 1080p/4K video numbers for the wgpu paths would be very different (here the "GPU" is the same CPUs).

Reproduce: `cargo build --release` then `iced/scripts/bench.sh idle|list|video|lp|editor` (calls `tools/run_scenario.sh iced <name> ...`), e.g. `tools/run_scenario.sh iced video-x --scenario video --streams 4 --res 1080 --fps 30 --backend gpu`. Variants by env: `SPIKE_ICED_VIDEO=handle|shader` (`image::Handle` per frame or a persistent wgpu texture; the default is shader on wgpu, handle on tiny-skia, because iced_wgpu never shows a large handle replaced every frame), `SPIKE_ICED_EDITOR=stock` (stock `text_editor`; the default is the own virtualized editor, since the stock one needs ~12 s to build 5 MB and ~24 s to its first frame). Tables: `python3 -I iced/scripts/table.py`.

Environment quirks: only URW fonts are installed and cosmic-text did not map generic sans-serif/monospace to them (default text rendered as dingbat glyphs), so fonts are named explicitly (Nimbus Sans / Nimbus Mono PS, `src/lib.rs`). `XDG_RUNTIME_DIR` and DRI3 warnings on stderr are harmless.

What `frame_cpu` covers: widget `update(RedrawRequested)` + `draw` (command recording) via a root probe widget. It does NOT include view build/layout (reported as notes `view_ms_mean`, `layout_ms_mean`: both well below 0.2 ms for all but the stock editor), rasterisation, GPU submit, present. It is therefore tiny (0.001-0.06 ms) everywhere. For real per-frame cost use `frame_interval_ms` in phases that redraw back-to-back (scroll/typing/video): there iced redraws as fast as it can (no vsync under Xvfb).

## Numbers

### idle (static form, 20 widgets; widgets page behaves the same)
| backend | frames drawn in 6 s | CPU% (whole run incl. startup) | RSS | threads |
|---|---|---|---|---|
| wgpu/llvmpipe | 3 | 2.6 / 4.3 | 148-158 MB | ~155 |
| tiny-skia | 3 | 1.0 / 0.8 | 27-28 MB | ~53 |
Nothing is drawn after the first ~3 frames (reactive rendering); no caret blink unless a text input is focused. (CPU% is startup dominated; per-second idle CPU is ~0.)

### list, 1,000,000 rows, custom virtualized widget `src/list.rs` (quads + `fill_text` per visible cell)
| config | scroll frames in ~7 s | frame interval p50 / p95 | CPU% | RSS |
|---|---|---|---|---|
| wgpu/llvmpipe | 2617 / 2575 | 2.5 / 3.3 ms | 599 / 586 | 172 MB |
| tiny-skia | 153 / 151 | 50 / 57 ms | 71 / 71 | 54 MB |
| wgpu + `--debug-overlay` | 1485 / 978 | 4.5-7.2 ms | 775 / 504 | 174 MB |
| tiny-skia + `--debug-overlay` | 10 / 10 | 1100-1260 ms | 84 | 55 MB |
Sort by column on 1M rows (header click works; also selection by click, filter text field) blocks the UI thread: filter "00ab" over 1M names 73-75 ms, sort by value 91-93 ms (release). Wheel scrolling and scrollbar thumb implemented; drag-select not done. After the scroll phase there are 2 frames in `idle_after` then nothing. The widget-composed alternative (`column` of `row`s in a clipped pin) was not benchmarked.
**tiny-skia pitfall found with perf (57% of CPU in memset):** passing a large `clip_bounds` to `Renderer::fill_text` makes tiny-skia rebuild its full-surface clip mask once per text per damage rect. With clip = whole list body: 830-950 ms per frame; with a tight per-cell clip (current code): 50 ms. The damage list during a list scroll is ~285 rects with 300% summed area (`damage-list.png` trail, numbers from `ICED_DAMAGE_DEBUG`), i.e. tiny-skia partial repaint does not help for scrolling content.

### editor (74,907 lines at 5 MB; `--text-bytes` N; synthetic data has ~66 B/line, not 50)
Stock `text_editor`, tiny-skia (wgpu on llvmpipe within noise except load; wgpu rows in results):
| size | `Content::with_text` | time to first frame (load_ms) | RSS | scroll interval p50 | typing interval p50 |
|---|---|---|---|---|---|
| 100 KB | ~190 ms (first call, incl. font system init) | 374-379 ms | 63 MB | 5.5 ms | ~5.5 ms |
| 1 MB | 5.4 s | 3.7-4.0 s (load note; build 5.4 s in an earlier run) | 364 MB | 5.4 ms | 5.6 ms |
| 5 MB | 10-11 s | 19.8 s | 1.7 GB | 5.5 ms | 5.5 ms |
(`Content::with_text` shapes the whole text because the buffer has no height yet; the first layout adds ~10 s more at 5 MB. After load, scrolling and typing 60 chars at 20/s into the middle are smooth (5.5 ms per redraw, no spikes above 25 ms) because cosmic-text lays out only visible lines.) wgpu: load 1.1-2.2 s at 100 KB, 5.8-9.2 s at 1 MB (loaded machine), 20.4 s at 5 MB (one 5 MB wgpu run timed out in the queue and has no JSON).
Custom virtualized editor `src/editor.rs` (Vec<String> lines, only visible lines drawn, caret, selection, undo/redo, clipboard, IME commit/position request, mouse click/drag select, gutter line numbers):
| size | load_ms | RSS | scroll interval p50 / p95 | typing interval p50 |
|---|---|---|---|---|
| 100 KB tiny-skia | 9 ms | 31 MB | 2.5 / 3.1 ms | 2.5 ms |
| 5 MB tiny-skia | 21 ms | 39 MB | 3.1 / 3.8 ms | 3.1 ms |
| 5 MB wgpu/llvmpipe | 80 ms | 162 MB | 3.2 / 4.4 ms | 2 ms |
Limits of the custom editor: fixed advance 8.4 px (assumes monospace metrics, wrong for wide/CJK glyphs), no word movement/selection by word, no wrap, no bidi, no highlighting, caret x for non-ASCII lines is approximate, IME preedit not drawn. Stock editor features: selection (mouse/keyboard), clipboard, IME (`InputMethod` Enabled/preedit), **no undo/redo**, no line numbers (`Content::line_count` + own gutter needed), wrap On/Off (`wrapping(None)` used).
Typing is driven by calling `Action::Edit(Edit::Insert(c))` / `Ed::Insert` from the scripted frame handler (not synthetic key events); real key input is covered only in the headless test for text_input.

### video (RGBA frames, `Handle::from_rgba(w,h,Bytes::from_owner(Arc<[u8]>))` per new frame = zero copy into iced; or `shader` widget with one persistent `wgpu::Texture` per tile + `queue.write_texture`)
presented/produced is summed over streams (10 s runs, run 1 and run 2 differ slightly), CPU% of one core.
| case | path / backend | presented/produced | CPU% | RSS | interval p50 |
|---|---|---|---|---|---|
| 1x1080p30 | handle, wgpu | 299-301 / 304 | 197-203 | 245-259 MB | 10 ms |
| 1x1080p30 | handle, tiny-skia | 301 / 301 | 51-57 | 125 MB | 16.5 ms |
| 1x1080p30 | shader, wgpu | 300 / 303 | 140-142 | 230 MB | 17 ms |
| 4x1080p30 | handle, wgpu | 1204-1208 / 1212 | 362, 229 | 426-792 MB | 6.6-6.8 ms |
| 4x1080p30 | handle, tiny-skia | 1188-1204 / 1204 | 89-92 | 193 MB | 18 ms |
| 4x1080p30 | shader, wgpu | 1200 / 1208 | 211-214 | 305 MB | 17 ms |
| 9x1080p30 | handle, wgpu | 1494-1530 / 2800-2860 | 139 | **9.9-10.4 GB** | 8.5 ms (p95 130-140) |
| 9x1080p30 | handle, tiny-skia | 2235-2271 / 2709-2718 | 98 | 310 MB | 32 ms |
| 9x1080p30 | shader, wgpu | 2476-2477 / 2727-2736 | 220-222 | 472-477 MB | 30 ms |
| 4x4k30 | handle, wgpu | 740-1000 / 1204-1220 | 109-138 | **6.3-8.7 GB** | 10-13 ms (p95 51-64) |
| 4x4k30 | handle, tiny-skia | 796-816 / 1204-1208 | 103 | 565 MB | 42-43 ms |
| 4x4k30 | shader, wgpu | 440-584 / 1232-1240 | 120-156 | 780 MB | 62-90 ms |
| 1x4k60 | handle, wgpu | 392-410 / 604-608 | 157-159 | **4.7-5.2 GB** | 4.8 ms (p95 36-38) |
| 1x4k60 | handle, tiny-skia | 382-383 / 602-604 | 101 | 416-429 MB | 23 ms |
| 1x4k60 | shader, wgpu | 314-388 / 609-614 | 158-195 | 492 MB | 23-32 ms |
`LP_NUM_THREADS=4`, 4x1080p30 wgpu: handle 1110-1192 / 1216 presented (CPU 105-147%, RSS 1.6-4.4 GB), shader 955-1140 / 1232-1236 (CPU 79-101%) versus 1204 and 1200 with all threads: llvmpipe thread count matters, and shader loses more frames (load average was 23-40 during these runs, so treat as indicative only).
Findings:
- **Per-frame `image::Handle` on the wgpu renderer grows memory without bound during the run** (RSS up to 10 GB for 9 streams, 5 GB for one 4K60 stream; frames are skipped as it thrashes). Cause by source reading (not profiled): each new handle id allocates in iced_wgpu's image atlas/cache; unused entries are only trimmed lazily. Short test runs hide it. The persistent-texture `shader` path is flat (230-780 MB). tiny-skia + handles is flat (125-565 MB) and cheapest in CPU here, but its raster cache decodes/scales on the CPU: 4K x4 reaches only ~80 of 120 fps.
- The `Image` widget kept requesting redraws (draws 986 vs ~360 in a 6 s smoke test of 4x1080p30, handle vs shader), i.e. frames drawn faster than the content changes with the handle path.
- Possible zero copy: `Bytes::from_owner` avoids a CPU copy into the handle, but the atlas upload copies again; the shader path does one `write_texture` of the producer's buffer (no staging copy by us; wgpu stages internally). Real zero-copy (dmabuf/shared texture import) would need own wgpu code via the `shader` widget (`Pipeline::new` gets the device/queue) and only works with the wgpu renderer; with tiny-skia the `shader` widget draws nothing (video falls back to handles).
- Sampling is bilinear on a single mip: 4K tiles downscaled to ~800x450 are not filtered well (aliasing); no mipmaps in stock image path.

## Testing / debug / live
See `TESTING.md`, `DEBUG.md`, `LIVE.md`, `WIDGETS.md`. Short: iced_test headless snapshot + click/type + selector dump + PNG compare work (1.2-2.5 s warm test, no display needed). Debug facilities (comet + beacon spans, time travel) work but need the external comet tool; dirty-rect/draw-call counts and GPU time are not available without patching (17-line patch done for tiny-skia damage). Hot reload (`cargo hot`, feature `hot`) patched in 0.4-0.9 s but the app answered "Types have changed. Restart to re-enable hotpatching." and no edit became visible (3 attempts), so no usable result.

## Build / size / deps
- `target/` (release + dev test profile): 2.7 GB; extra builds: target-hot 2.5 GB, target-dbg 1.4 GB, target-dmg 1.4 GB (all under spikes/iced, ignored in .gitignore). Clean release build was about 2 min on a loaded machine (not for the coordinator's final numbers). Release binary 36.6 MB.
- `grep -c '^name =' Cargo.lock` = 554 (includes optional crates pulled by the `debug`/`time-travel`/`hot` features); `cargo tree -e normal --prefix none | sort -u | wc -l` = 458 for the default feature set.
- Licenses of the normal tree (read from each crate's Cargo.toml): all MIT / Apache-2.0 / BSD-2/3 / ISC / Zlib / Unlicense / 0BSD / CC0 combinations. Unusual: `self_cell` 1.3 `Apache-2.0 OR GPL-2.0-only` (take Apache), 2 crates `(MIT OR Apache-2.0) AND Unicode-3.0`, 1 `CC0-1.0`, `r-efi` (LGPL only as one option, per the iced-reference notes, not re-checked). No GPL-only/LGPL-only crate seen.

## Strengths
- Reactive: idle = 3 frames then nothing, ~0 CPU, on both renderers.
- tiny-skia is a real CPU renderer: whole app (list, editor, video) works with no GPU, 27-55 MB RSS for text UIs.
- Writing a custom widget on `advanced::Widget` is easy and fast: virtualized list (1M rows) and editor (5 MB, 21 ms load) took ~200-380 lines each and beat stock widgets by large factors.
- Headless testing exists in-tree (`iced_test`), renders without a window server and bundles a font.
- Elm architecture + devtools/time travel via comet; messages are inspectable.
- Shader widget gives a clean persistent-texture video path with flat memory.

## Weaknesses / surprises
- Stock `text_editor` 5 MB: 10 s build + 20 s to first frame + 1.7 GB RSS; no undo/redo; no line numbers. Fine once loaded.
- Per-frame `image::Handle` on wgpu leaks/grows RSS to GBs; the stock `Image` widget is not suited to video.
- tiny-skia: cost depends on clip bounds passed to text (830 ms vs 50 ms per frame, found by perf); scrolling content repaints ~everything (damage useless); debug overlay with many quads is 100x slower on tiny-skia.
- No public frame/dirty-rect/draw-call stats, no GPU timing; devtools overlay is just an external TCP tool (comet) that you must build yourself from git.
- Hot reload failed here; whole feature set marked experimental ("very experimental").
- No stock virtualized list/table, tabs, menu bar, dialog, date/color picker, tree, spinner (see WIDGETS.md; `iced_aw` etc. unverified).
- `fill_text` anchors Right/Center alignment at `position` not at the bounds' left edge (undocumented gotcha, cost me a debugging round).
- Text rendering with missing generic font families renders dingbats instead of falling back.

## Not done / caveats
- iced_aw and other third-party crates not compiled. IME and clipboard not exercised in a real session (no IME/X clipboard in the container), only code paths present. Drag-select in the list not implemented. `--screenshot` flag not implemented (X screenshots via run_scenario.sh instead). Time-travel rewind UI not driven. Hot reload unresolved. 5 MB wgpu stock-editor run 1 has no JSON (queue timeout).
