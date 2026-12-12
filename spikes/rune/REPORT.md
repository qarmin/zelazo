# Rune spike report

Facts first, then the list of strengths and weaknesses. Everything was built and run here; "plan" means the README/PLAN.md says so and I could not find it in the code.

## Subject and setup

- Rune, `https://github.com/anomalyco/rune`, branch `dev`, shallow clone at **commit `fca5ad7834a386739f321b51a6e8ded5a0aed8be`** (committed 2026-11-26 03:54 +1000), in `vendor/rune`. The measurements and findings below were taken on commit `40504db3b7ba` (2026-11-11); the spike was moved to `fca5ad7` (1390 commits later) on 2026-11-25 without code changes and not re-measured. MIT. Pre-release, "we don't take pull requests". The spike depends on `rune` and `rune-kit` by path; the repo's `rust-toolchain.toml` pins 1.99.1, which is also this machine's stable.
- Not modified: no patch files were needed (`patches/` does not exist). Since `fca5ad7` Rune patches crates.io crates in its own workspace (`winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga`, three `accesskit_*`; `vendor/rune/vendor/*`) and cargo does not inherit `[patch]` from a dependency, so the spike's and `hot-demo`'s `Cargo.toml` repeat that `[patch.crates-io]` list; without it `rune-text` fails to resolve (`parley_engine` has no feature `line-dictionaries`). The only thing outside the spike dir that was touched is build output under `vendor/rune/target` (examples build and the hot-patch launcher).
- Machine: 24 cores, 29 GB RAM, no GPU, Vulkan = lavapipe/llvmpipe (LLVM 21.1.8, 256-bit). Windows run under Xvfb through `tools/run_scenario.sh` (X11 backend of winit). **Other agents were compiling and benchmarking on the same box the whole time**: load average at the start of each run is listed in the tables (6 to 52). The spec's "re-run if load above ~8" could not be satisfied, so every configuration has two runs and the load, and I only call a number solid where both runs agree. Real-GPU numbers were not obtainable and none are claimed.
- Commands: `cd spikes/rune && cargo build --release`, then `spikes/tools/run_scenario.sh rune <name> --scenario ... --duration-secs 10`. Raw JSON and the Xvfb screenshots are in `spikes/results/rune-*.json|png`. The matrix scripts are `tmp/bench_all.sh`, `tmp/bench2.sh` (scratch, gitignored; they call `run_scenario.sh` for each configuration twice). Extra env vars that select variants (the CLI contract has no flag for them): `SPIKE_RUNE_LIST=table|raw`, `SPIKE_RUNE_EDITOR=virtual|stock` (virtual is the default since the stock field takes over a second per frame at 5 MB), `SPIKE_RUNE_VIDEO=pixels|bgra|nv12`, `SPIKE_RUNE_ARGV="<rune flags>"` (forwarded to Rune's own headless tooling).
- `rec.note("frame_cpu_covers")`: frame_begin is the start of `poll` (first thing in a frame), frame_end is `App::on_frame_encoded` for a `Drawn` frame, i.e. after view + layout + paint + encode + submit (`FrameEncoded::at`). Present, swapchain wait and lavapipe's raster threads are not inside it, they show in process CPU %. The recorder is restarted at the first `poll`, so wall/CPU exclude process start and window creation (reported separately as `first_frame_ms_since_process_start`).
- `--backend cpu` exits with code 3: Rune is wgpu-only (Vulkan and DX12 features compiled on Linux/Windows, Metal on Apple, WebGPU on the web, **no GL/GLES backend**). Lavapipe is the only "CPU path" and it is a Vulkan driver. `rune-ref` is a scalar CPU oracle of the instance stream used for golden tests, not a shipping software renderer (see Weaknesses).

## What is real and what is plan

| README / PLAN claim | status found in the code and in runs |
|---|---|
| headless: render PNG, dump element tree, scripted input | **real and good**: `--snap`, `--tree`, `--script`, `--frames`, `--strip`, `--video`, `--html`; no window server needed; deterministic (two renders, 0 differing pixels); 0.75 s wall for a 91-frame scripted run + PNG + tree |
| own wgpu renderer, SDF uber-quad pass | real: one instanced pipeline, one draw call per frame (rects, shadows, gradients, glyph atlas, images, video) |
| own text, Parley/skrifa | real: Parley 0.12 layout, swash/skrifa outlines, own "Windfoil" glyph coverage on the GPU, CoreText-matching modes. Inter 4.1 embedded (OFL). Only fonts it bundles are Inter (and IBM Plex Mono for web); the `Mono` family slot defaults to Inter unless the app registers a mono font; `Family::SystemMono` uses fontconfig |
| Taffy layout | real (own `rune-taffy` store with cache retention) |
| keyed retained tree with `Model<T>` | keyed tree real; there is **no `Model<T>` type**: state is one plain Rust struct `S`, `fn view(&S, &mut Cx<S>) -> El`, handlers get `&mut S` |
| springs | real, a first-class feature (per-property analytic springs, retargeting, presence transitions) |
| subsecond hot patching (`hot` feature) | **real** after setting up `dx`; ~1.0 to 1.2 s edit-to-pixels for view edits (LIVE.md) |
| sum-tree virtual list | **not implemented**: `El::virtual_rows` + a `Vec<f32>` prefix-sum rebuilt when any height changes; works for 1M rows with fixed height (below) |
| Zed sum_tree/rope text editing, 100 MB files | **not implemented**: `TextEdit` holds a `String`; one `text_input` re-shapes the whole text per keystroke (author's own measurement: 12 ms at 50 KB, 46 ms at 200 KB on an M4 Pro); 100 MB target is plan |
| native-surface primitive for video | macOS (IOSurface/Metal) and Windows (D3D shared textures) only; **Linux has only a CPU byte upload** (`push_bytes` BGRA or NV12); `Player` (decode + audio) reports "unsupported" off macOS/Windows |
| experimental web target | exists (`WEB.md`, `examples/web-hello`); not built here |
| AccessKit tree as agent inspector | AccessKit tree real (`--tree` JSON, `Runtime::accessibility_json`, AT-SPI on Linux); the planned inspector **socket** and per-node source locations are not there ("No AccessKit or inspector socket (the CLI flags stand in)") |
| zero GPU submissions at rest | **real**: idle form drew 1 frame in 10 s, 0.6 to 1.0 % of one core (startup excluded) |
| 120 Hz / Apple-first | the repo is Mac-first: Metal backend, AVPlayer, CoreText matching, native menus, IME all macOS-first; Linux/Windows are supported by winit + wgpu but get the fewest platform features |

## Build, size, dependencies

- Clean release build of the spike (before any app code, deps only): **2 min 51 s wall, 13 min CPU** (`time cargo build --release`) measured while load average was ~70, so it is a pessimistic upper bound; the coordinator measures it properly later. A dev (`cargo test --no-run`) build from clean took 1 min 48 s wall (load ~25). Incremental release after an app edit: ~55 s observed once under load 15-30 (one `rune` + `rune-kit` crate recompile is included because of the first link; not a clean measurement).
- `du -sh target` after release + dev + test builds: **3.1 GB** (release 1.3 GB, debug 1.8 GB); the release binary is 52 MB unstripped (`debug = 0`), links only libxkbcommon dynamically (wayland/x11/vulkan are dlopened at run time).
- Hot-patch builds live in `vendor/rune/target` (1.6 GB for the tiny `hot-demo`), examples build: see below.
- Dependencies: `grep -c '^name =' Cargo.lock` = **474** packages (all platforms); **300** on x86_64-linux (`cargo metadata --filter-platform`); `cargo tree -e normal --prefix none | sort -u | wc -l` = 381 name+version lines. Direct: `rune`, `rune-kit` (+ `rune-highlights`, `rune-motion`, `rune-staging`, `rune-taffy`), heavy ones: wgpu 30, winit 0.30, taffy 0.15, parley 0.12, swash, skrifa, accesskit (+unix/zbus/tokio for AT-SPI and portals), resvg, image, arboard, fontique, ICU4X segmenter data (`complex-scripts`, 3.8 MB of dictionaries), blake3.
- Licenses on the Linux target: MIT, Apache-2.0, MIT OR Apache-2.0, Zlib, BSD-2/3, ISC, Unicode-3.0 (ICU4X data), Unlicense OR MIT (memchr, byteorder-lite, termcolor), CC0-1.0 OR Apache-2.0 (blake3), 0BSD OR ..., all fine. **Not on the Linux tree but in `Cargo.lock`**: MPL-2.0 (`symphonia*`, `opuscule`: macOS-only default feature `ogg-audio`), BSL-1.0 (`clipboard-win`, `error-code`: Windows), `r-efi` (MIT OR Apache-2.0 OR LGPL-2.1-or-later, UEFI). Bundled fonts: Inter (SIL OFL 1.1) embedded in the binary, IBM Plex Mono (OFL) for web. The framework itself is MIT, "(c) Anomaly".

## Results

All numbers: release build, `tools/run_scenario.sh` (Xvfb 1920x1200 + lavapipe, `LP_NUM_THREADS` unset unless named), 10 s unless stated, window 1600x900 logical at scale 1.0. "frame ms" is the spec's `frame_cpu_ms` (poll start to frame submitted, CPU wall time, not GPU). Runs `-a` and `-b` were taken while other agents were compiling and benchmarking (load average column); run `-c` was taken later when the box was quiet (load 2 to 6) and is the most trustworthy; where `-a`/`-b` disagree with `-c` believe `-c`.

### 1. idle (`--scenario idle`, form with ~20 widgets)

Command: `tools/run_scenario.sh rune idle-a --scenario idle --duration-secs 10` (variant with a focused text input: `EXTRA_ENV=SPIKE_RUNE_IDLE_FOCUS=1`).

| run | wall | process CPU | frames drawn | peak RSS | first frame after process start |
|---|---|---|---|---|---|
| idle-a (load 15) | 10.0 s | 0.06 CPU-s (0.6 %) | 1 | 144 MiB | 396 ms |
| idle-b (load 9) | 10.0 s | 0.10 CPU-s (1.0 %) | 1 | 145 MiB | 186 ms |
| idle-focused-a (text input focused) | 10.0 s | 0.11 CPU-s (1.1 %) | 1 | 144 MiB | 138 ms |
| idle-focused-b | 10.0 s | 0.08 CPU-s (0.8 %) | 1 | 145 MiB | 139 ms |

After the first frame Rune draws nothing and uses ~0 CPU (the 0.06 to 0.1 CPU-s is the one frame plus the app's own quit timer). **No blinking caret exists** in this revision: a focused field is also idle (there is an unmerged upstream branch named `caret-blink`). The very first frame of the very first run cost 995 ms of `encode` on lavapipe (pipeline/shader compile), 18 to 56 ms in later runs. A page with a `Spinner`/`Loader` (the widgets page) is not idle: it drew 1200 to 1447 frames in 6 s (200 to 240 fps, 500 to 580 % CPU) because AutoVsync gives no pacing on Xvfb/lavapipe and a looping animation redraws every frame; on a real vsynced display that would be capped at the refresh rate, but I could not verify it.

### 2. video (`--scenario video`)

Command pattern: `tools/run_scenario.sh rune video-4x1080p30-c --scenario video --streams 4 --res 1080 --fps 30`.

**Upload path used by default**: `rune::Pixels` (`Pixels::set(width, height, Vec<u8>)` per new frame, shown with `El::pixels_fit(&pixels, SurfaceFit::Fit)`). It is the documented live-RGBA API: thread-safe handle, `set` from any thread, coalesces sets between frames and wakes only windows that show it, lives in 1024^2 RGBA pages or an exact-size standalone page for bigger images (up to 8192 px a side), same-size updates reuse their slot and do a row copy + upload with no mip work. I saw no leak or growth (RSS flat for the whole run, 362 MiB for 4x1080p, 884 MiB for 4x4K, which includes the 8-frame source ring). The copy that cannot be avoided with this API is the `Vec<u8>` argument: I must `to_vec()` the shared `Arc<[u8]>` frame (8.3 MB at 1080p, 33 MB at 4K) per frame, then Rune copies it again into its page and wgpu stages it again. Two more paths exist for non-macOS: `NativeSurface::push_bytes` with a packed `BGRA` or `NV12` (full-range, BT.601/709) `ByteFrame`, converted on the GPU in a video shader (`SPIKE_RUNE_VIDEO=bgra|nv12`; the RGBA->BGRA swizzle and the RGBA->NV12 conversion are done once up front, outside the timing, because a real decoder would deliver NV12 directly). Zero-copy: only macOS (IOSurface to Metal texture) and Windows (D3D12 shared texture); on Linux there is no dmabuf/VAAPI/Vulkan external-memory import.

| run | load at start | presented/produced | frame ms mean / p95 | update ms mean | encode ms mean | CPU % | RSS MiB |
|---|---|---|---|---|---|---|---|
| video-1x1080p30-a | 31.67 | 135/334 (40%) | 57.8 / 79.0 | 3.959 | 29.318 | 114 | 274 |
| video-1x1080p30-b | 13.04 | 295/306 (96%) | 15.9 / 28.0 | 1.580 | 11.142 | 281 | 269 |
| video-1x1080p30-c | 3.87 | 301/304 (99%) | 5.4 / 9.3 | 0.487 | 4.479 | 493 | 274 |
| video-1x4k60-a | 13.66 | 330/611 (54%) | 27.1 / 29.5 | 5.392 | 20.144 | 346 | 631 |
| video-1x4k60-b | 15.66 | 301/610 (49%) | 29.5 / 33.2 | 6.670 | 21.552 | 320 | 599 |
| video-1x4k60-c | 3.46 | 365/609 (60%) | 24.4 / 26.6 | 5.332 | 17.686 | 376 | 599 |
| video-4x1080p30-a | 52.00 | 1098/1232 (89%) | 19.5 / 41.7 | 5.088 | 6.529 | 336 | 362 |
| video-4x1080p30-b | 17.68 | 1200/1220 (98%) | 15.9 / 21.9 | 4.746 | 5.615 | 359 | 361 |
| video-4x1080p30-c | 3.43 | 1201/1220 (98%) | 11.9 / 16.5 | 3.546 | 4.250 | 371 | 362 |
| video-4x1080p30-lp4-a | 10.06 | 1196/1220 (98%) | 24.4 / 28.1 | 4.886 | 5.142 | 216 | 361 |
| video-4x1080p30-lp4-b | 13.58 | 1128/1224 (92%) | 31.8 / 35.1 | 8.219 | 6.373 | 227 | 362 |
| video-4x1080p30-lp4-c | 5.73 | 1200/1220 (98%) | 22.7 / 25.9 | 4.371 | 4.781 | 211 | 361 |
| video-4x4k30-a | 24.52 | 437/1228 (36%) | 89.7 / 100.8 | 24.920 | 59.092 | 198 | 887 |
| video-4x4k30-b | 13.03 | 353/1232 (29%) | 111.0 / 118.7 | 32.367 | 68.259 | 173 | 884 |
| video-4x4k30-c | 3.22 | 434/1220 (36%) | 89.9 / 98.5 | 30.777 | 53.656 | 198 | 884 |
| video-9x1080p30-a | 39.04 | 2451/2745 (89%) | 33.1 / 41.6 | 16.246 | 11.541 | 347 | 481 |
| video-9x1080p30-b | 18.10 | 2345/2754 (85%) | 34.5 / 40.2 | 14.865 | 13.416 | 331 | 481 |
| video-9x1080p30-c | 1.80 | 2666/2745 (97%) | 27.7 / 32.2 | 12.289 | 10.462 | 370 | 481 |
| video-bgra-4x1080p30-a | 19.00 | 592/1236 (48%) | 61.0 / 84.3 | 5.459 | 12.202 | 340 | 697 |
| video-bgra-4x1080p30-b | 15.53 | 1092/1224 (89%) | 22.4 / 46.6 | 2.349 | 3.187 | 854 | 689 |
| video-nv12-1x4k60-a | 25.88 | 490/609 (80%) | 16.6 / 39.1 | 1.080 | 1.649 | 1098 | 676 |
| video-nv12-1x4k60-b | 26.48 | 418/611 (68%) | 20.0 / 44.8 | 1.168 | 2.225 | 929 | 677 |
| video-nv12-4x1080p30-a | 19.10 | 1048/1224 (86%) | 19.3 / 50.5 | 0.867 | 2.008 | 936 | 423 |
| video-nv12-4x1080p30-b | 21.73 | 1065/1243 (86%) | 20.6 / 45.7 | 0.942 | 2.194 | 890 | 419 |
| video-nv12-4x4k30-a | 23.69 | 520/1236 (42%) | 72.0 / 116.3 | 6.146 | 13.629 | 732 | 1097 |
| video-nv12-4x4k30-b | 19.87 | 392/1244 (32%) | 95.9 / 166.8 | 8.087 | 20.311 | 553 | 1097 |

Reading the table:
- 1080p is fine on lavapipe up to 9 tiles: `-c` presented 97 to 99 % of produced frames for 1, 4 and 9 streams at 30 fps. Process CPU is 370 to 490 % (almost all llvmpipe raster threads, not the app: `update` is 0.5 to 12 ms). `LP_NUM_THREADS=4` keeps 98 % presented but process CPU drops to 211 % and frame ms doubles (11.9 to 22.7 ms), i.e. the software rasteriser is the whole cost.
- 4K is the wall: 4x4K30 presents only 29 to 36 % (≈10 fps per stream), `encode` 54 to 68 ms and `update` 25 to 32 ms per frame (two 33 MB memcpys per stream per frame happen inside `update` because `poll` calls `Pixels::set`); 1x4K60 gets 49 to 60 % (≈30 fps). RSS 0.9 GB for four 4K streams.
- NV12 (`video-nv12-*`) cuts `update` from 25 to 32 ms to 6 to 8 ms for 4x4K, presents more at 4K (1x4K60 68 to 80 % vs 49 to 60 %; 4x4K 32 to 42 % vs 29 to 36 %) but slightly fewer at 4x1080p (86 % vs 98 %), and process CPU goes to 550 to 1100 % because the YUV to RGB conversion runs in the shader on llvmpipe (on a real GPU this is the efficient path: 1.5 B/px instead of 4, no CPU swizzle). BGRA via `push_bytes` is no better than `Pixels` (one run 48 %, one 89 %).
- Rune's own `video-tiles --bench-native` (framework example, byte upload path on Linux, 60 Hz, copied from its stdout; it ran for ~20 s concurrently with my bench2, so treat as indicative): 1 tile 1080p CPU 2.7 ms / GPU(llvmpipe) 5.5 ms, 4 tiles 12.2 / 14.9 ms, 9 tiles 35.2 / 34.0 ms, 1x4K 12.9 / 16.2 ms, 1x5K 45 / 92 ms. Its GPU numbers are timestamp queries of the render pass on lavapipe. Raw: `tmp/ex/bench-native.json`.
- Real GPU: lavapipe makes upload, YUV conversion and scaling all CPU work, so these numbers say nothing about PCIe bandwidth or GPU scaling cost; on a real GPU the per-frame CPU cost would be dominated by the two memcpys and `write_texture` staging (about 25 ms per frame for four 4K frames of copying here), and NV12 would roughly halve upload bytes.

### 3. list (`--scenario list`, 1,000,000 rows)

Row = index, name, value (right-aligned, 2 decimals), coloured status chip, progress bar; header row; 5 columns; scripted scroll over `scroll_fraction(t)` for 7 s, then 3 s `idle_after`. The script moves ~28 million px in 6 s, i.e. every frame mounts a completely new window of rows: this is a worst case for text shaping, not for the virtualization itself.

Two implementations: **stock `rune_kit::Table`** (`list-table-*`, `SPIKE_RUNE_LIST=table`, default) and **raw `El::virtual_rows` + `virtual_rows_version`** with my own header (`list-raw-*`, `SPIKE_RUNE_LIST=raw`). Stretch goals: sortable headers (stock: click a header, I sort a `Vec<u32>` permutation, 1M rows by value in 91 ms measured headless; raw: click `#`, `Name` or `Value`), row selection (stock: click, shift/ctrl multi-select, cursor + keyboard; raw: click), resizable columns (stock only). **Not done: filter text field, drag-select.**

| run | load | scroll frames | frame ms mean / p50 / p95 / max | update ms mean | idle_after frames | CPU % | RSS MiB |
|---|---|---|---|---|---|---|---|
| list-table-1M-a | 7.03 | 100 | 67.2 / 58.8 / 62.6 / 867 | 63.215 | 2 | 100 | 362 |
| list-table-1M-b | 14.42 | 91 | 74.1 / 63.5 / 69.7 / 987 | 69.864 | 2 | 98 | 361 |
| list-table-1M-c | 4.12 | 98 | 68.2 / 60.0 / 63.9 / 817 | 64.388 | 2 | 100 | 362 |
| list-raw-1M-a | 6.16 | 153 | 40.7 / 30.7 / 40.2 / 1500 | 34.933 | 2 | 95 | 362 |
| list-raw-1M-b | 10.56 | 291 | 20.3 / 16.4 / 21.7 / 1014 | 17.813 | 2 | 128 | 362 |
| list-raw-1M-c | 4.85 | 373 | 15.6 / 12.5 / 16.3 / 1016 | 13.602 | 2 | 150 | 361 |

Reading the table:
- A million rows virtualize fine: ~140 realized rows (1644 to 1717 elements in the overlay, 130 of them text) and 362 MiB peak RSS vs 176 MiB at 10k rows, so about 190 bytes of bookkeeping per row (`keys: Vec<String>`, `HashMap<String, Row>`, `row_heights`, prefix sums). The first frame costs about 0.9 to 1.5 s (max column) because the first commit creates the 1M keys; the framework's own target is "first viewport <= 100 ms".
- The stock `Table` is O(N) per commit: it does not pass `virtual_rows_version`, so its `row_id` (a `String` per row) runs for all 1,000,000 rows on every committing frame: 60 to 68 ms/frame at 1M (10k rows: 14 ms, 100k: 24 ms in my first probe). With `virtual_rows_version` the same work drops to 12.5 to 16 ms/frame (the remaining cost is shaping ~100 fresh text runs per frame at this scroll speed, plus lavapipe). A fix in `rune-kit` would be ~10 lines (let the app pass a version into `Table`), see patch sizes below.
- A scroll commits the view every frame here (the scenario drives the scroll from `poll` with `Tx::scroll_to_instant`, which the framework warns against in debug builds: "an app stepping its own scroll glide"); user wheel/trackpad scrolling is runtime-owned and does not re-run the view.
- Idle after scrolling: 2 frames in 3 s, no repaint.
- The height index is **not a sum tree**: a `Vec<f32>` of prefix sums rebuilt whenever a measured row height differs from the estimate; fixed-height rows never trigger it, variable-height 1M-row lists were not tested.

### 4. editor (`--scenario editor`, `data::text(N)`)

Phases: `load` (first drawn frame via `load_ms`), `scroll` (40 % of the run, programmatic), `typing` (the 60 chars of `TYPING_TEXT` at 20 chars/s as real `Key::Text` events through `Tx::send_key`, which routes like keyboard input, into the middle of the document, caret following), `idle_after`. Stock widget = multi-line `rune::text_input` (the engine under `rune_kit::TextArea`) inside a scroll viewport, mono `Family::SystemMono`, no wrap needed (lines are ~50 chars; Rune wraps by default, there is no "soft wrap off" switch except `.scroll_x()` for the whole content).

| run | load | load_ms | scroll frames / ms mean p95 | typing frames / ms mean p95 | CPU % | RSS MiB |
|---|---|---|---|---|---|---|
| editor-stock-1000000 | ? | 322 | 798 / 2.4 2.7 | 5 / 1385.4 4695.2 | 262 | 419 |
| editor-stock-100k-a | 13.54 | 178 | 758 / 2.4 2.9 | 61 / 18.8 20.3 | 237 | 183 |
| editor-stock-100k-b | 10.51 | 193 | 621 / 3.0 3.6 | 61 / 20.1 23.4 | 200 | 183 |
| editor-stock-150000 | ? | 189 | 659 / 2.8 3.3 | 61 / 27.2 30.0 | 215 | 202 |
| editor-stock-200000 | ? | 194 | 668 / 2.7 3.2 | 61 / 35.2 40.7 | 224 | 203 |
| editor-stock-300000 | ? | 217 | 702 / 2.6 3.1 | 44 / 66.3 95.8 | 236 | 227 |
| editor-stock-5000000 | ? | 1039 | 759 / 2.6 3.0 | 3 / 4703.1 13267.3 | 191 | 1079 |
| editor-virtual-1M-a | 16.09 | 194 | 247 / 11.5 22.0 | 61 / 12.6 24.3 | 108 | 180 |
| editor-virtual-1M-b | 24.28 | 249 | 181 / 16.5 33.9 | 61 / 25.6 41.2 | 89 | 179 |
| editor-virtual-5M-a | 22.85 | 196 | 205 / 15.5 34.8 | 61 / 7.1 16.8 | 102 | 196 |
| editor-virtual-5M-b | 25.54 | 226 | 157 / 20.2 33.0 | 61 / 14.3 25.7 | 90 | 196 |

Reading the table:
- Stock editor: **load and scroll are cheap at every size** (first frame 0.2 s up to 1 MB, 1.0 s at 5 MB; scroll frames 2.4 to 3 ms, because layout is cached and scroll is runtime-owned) **but every keystroke costs O(document)**: typing-frame mean 19 ms at 100 KB, 27 ms at 150 KB, 35 ms at 200 KB, 66 ms at 300 KB (frame intervals then slip below 20 chars/s: 44 frames of 60), **1.4 s at 1 MB, 4.7 s mean (13 s worst) at 5 MB**, with RSS 1.08 GB at 5 MB (a `String` plus a full Parley layout, plus a `TextEdit` clone per view build). That matches the authors' own research note (`research/27-long-note-editing.md`: 12 ms per keystroke at 50 KB, 46 ms at 200 KB on an M4 Pro). The target in PLAN.md (100 MB file, first viewport <= 250 ms) is not met and not close: there is no rope, no virtualized editor widget.
- My custom virtualized editor (the default, `SPIKE_RUNE_EDITOR=virtual`, `src/editor.rs`, ~110 lines): `Vec<String>` lines in `El::virtual_rows` with a line-number gutter and a drawn caret element, `AppSpec::on_key` for typing, Enter, Backspace. It loads 5 MB (~100k lines) in 0.2 s, scrolls at 12 to 20 ms/frame on lavapipe and types at 7 to 26 ms/frame (the `-a` runs 7 and 13 ms, the `-b` runs at load 25 gave 14 and 26 ms). What it **lacks** compared with the stock field: selection (none), mouse caret placement, undo/redo, clipboard, IME (Rune supports IME for app-drawn editors via `.ime_cursor()` + `App::on_ime`, I did not wire it), key repeat and arrows, horizontal scroll, wrapping, syntax colours. Each of those is custom work on top of the text/rows primitives.
- Stock field features (from the README, `edit.rs`, tests; not all exercised here): caret and selection with shift/double/triple click, word/line selection, undo/redo (consecutive typing grouped, 128 edits or 1 MiB history cap, so history is dropped for huge edits), clipboard copy/cut/paste (text and HTML; Linux through arboard X11/Wayland data-control), IME through winit (`Ime::Preedit/Commit`, not testable on this machine), rich text marks/blocks/pills (`TextEdit::rich()`), spellcheck hooks, secure fields.
- Typed text lands only where the caret is: while building the virtual editor I first typed into the middle of the document while the viewport sat elsewhere and Rune correctly reported `Unchanged` frames (nothing visible changed, no present); I scroll to the caret line when typing starts.

### 5. widgets (`--scenario widgets`)

One scrollable page with button variants, checkbox, switch, radio, custom slider, text input, password, text area, select, segmented control, progress, spinner, loader, badge, card, list, accordion, collapsible, dialog, a live `Pixels` image, an SVG (`ImageCache::svg`) and a `canvas` sine polyline. `results/rune-widgets.png`. Full table in `WIDGETS.md`. (As said above, the page is not idle because of the spinner.)

### Testing, debugging, live edit

See `TESTING.md` (headless PNG, compare, scripted click/type, tree dump, `cargo test` 0.39 s warm), `DEBUG.md` (what exists, `--debug-overlay`, what needs a patch), `LIVE.md` (hot patching: about 1.0 to 1.2 s edit to pixels).

### Examples from the repo (built and run)

`cd vendor/rune && cargo build --release -j 8 -p hello -p kit-gallery -p video-tiles -p settings -p todo`: **2 min 08 s wall, 12 min 49 s CPU** on a loaded box into the vendor workspace's own `target` (pinned `Cargo.lock`, so it compiled a second, slightly different dependency set than the spike's). Headless renders, no display: `hello --snap` 0.25 s, `todo` 0.22 s, `settings` 0.44 s, `kit-gallery --scene <id>` 0.23 s (131 scenes), `video-tiles --snap`. The windowed spike also ran every scenario under Xvfb. All examples look as the README images (`tmp/ex/settings.png`). Binaries are 43 to 50 MB. Not built: the web examples (needs `wasm32` target and `wasm-bindgen-cli`), `luau-panel`, the macOS-only tests.

## Strengths

- Best-in-class agent testability: the real runtime and renderer run headless on a virtual clock, with PNG, element tree (plus AccessKit tree with roles/names/values/actions), scripted pointer/keyboard/IME/paste/file-dialog/drag/resize input, frame strips and video export; deterministic (0 of 480000 pixels differ between two renders); the whole cycle is 0.25 to 0.75 s with no display. In-process `Runtime` tests need no GPU at all.
- Hot patching actually works on Linux: ~1.0 to 1.2 s from saving a view edit to changed pixels, state and springs preserved, compile errors do not kill the app.
- Truly idle: one frame, ~0 CPU, even with a focused text field (no caret blink); `Unchanged` frame detection; frame/commit/interaction instrumentation in the framework.
- Rendering is a single instanced draw call; text rendering quality is a first-class feature; springs, presence transitions and layout animation are built in rather than bolted on.
- Virtual rows work for 1M rows at fixed row height with ~360 MiB; a live-RGBA `Pixels` type that coalesces and uploads rows without leaking; NativeSurface already models NV12/BGRA with colour matrices, fit/fill and rounded corners.
- A fairly large, themable, accessible component kit (~40 components, Table, Tree, TabStrip, SplitView, Markdown, Diff), a11y goldens, a built-in storybook (`App::playground`).
- Linux works: X11 and Wayland through winit, lavapipe is enough to run everything on a GPU-less box, no GL needed, binary links only libxkbcommon.

## Weaknesses

- Large-text editing is not implemented: one `String`, whole-text reshape per keystroke (1.4 s at 1 MB, 4.7 s at 5 MB here); the sum-tree/rope plan is future work. A custom virtualized editor is easy for display and typing but selection/undo/IME/clipboard would all be new work.
- Linux is a second-class platform for video and native integration: `Player` (decode+audio) only on macOS and Windows; no zero-copy import on Linux; native menus macOS only; IME, a11y bus and file dialog portals not testable here.
- No software renderer: wgpu Vulkan/DX12 only (no GL/GLES backend), so a machine without a Vulkan driver (not even lavapipe/SwiftShader) cannot run it. `rune-ref` is a scalar oracle that consumes the instance stream, not a product renderer; on lavapipe the CPU cost is very high (370 to 490 % of a core for 1080p video tiles, 500 to 580 % for a spinner page).
- Widget set shaped by a coding-agent app: no slider, range slider, number spin, date or colour picker, plot, docking, virtual keyboard; no ready menu bar on Linux/Windows; `Table` does not scale to a million rows without a (tiny) patch.
- Pre-release and unstable by design: "we don't take pull requests", pins of `dev` revs, no crates.io, API changes at any time (the changelog has 2,900 lines for a repo with no releases); 3,000-line README as the main API doc; strong macOS bias (Metal backend, CoreText-matching text modes, AVPlayer, display-link pacing); toolchain pinned to the latest stable.
- Tooling rough edges seen: hot launcher fails on a path dependency on the Rune workspace (wants a git dep), compiles into `vendor/rune/target` with 2 jobs, and its automatic relaunch after a restart-needed edit failed twice here with `mold: fatal: ...libdeps-*.a: unknown file type` (a 0-byte archive; deleting it fixes the start; the global `mold` linker config may be involved). New functions in the view file are refused until a manual restart.
- Build weight: 300 crates on Linux, 2 min 51 s clean release build (under load), 3.1 GB `target` for spike + tests, 52 MB binary, plus 1.6 GB more for the hot-patch build.

## Surprises

- The "agent-first" claims are mostly delivered, which is not typical for a toolkit at this age.
- The stock multi-line field scrolls and loads a 5 MB text in about a second, yet cannot type into it; the cost is entirely per-edit.
- `Family::Mono` is not a monospace font by default (the slot defaults to Inter); `SystemMono` uses fontconfig. The text system has no fallback font for CJK on this machine (`日本` in the generated text is blank).
- Scrolling programmatically from `poll` is the slow path (view re-runs each frame); wheel scrolling is the fast path.
- The first Linux frame needs ~1 s on a cold lavapipe shader cache.
- `Tx::send_key` is the correct way to simulate typing in-process; a key sent while no field has focus reaches `AppSpec::on_key`.

## Workarounds used

`SPIKE_RUNE_ARGV` for forwarding Rune's own CLI (`--snap`, `--script`, `--tree`) since the spike CLI owns argv; raw `virtual_rows` list with `virtual_rows_version`; custom slider; custom virtualized editor; separate `hot-demo` crate for hot patching; `XDG_CACHE_HOME` redirect for the launcher mirror; deleting the 0-byte `libdeps-*.a` after a failed relaunch.

## Missing features and size of a patch

| gap | where | patch size |
|---|---|---|
| `Table` passes no `virtual_rows_version` (O(N) per commit) | `rune-kit/src/table.rs` | ~10 lines: a `version` setter on `Table` forwarded to `.virtual_rows_version(..)` |
| Large-text editing (rope, per-paragraph layout cache, virtualized lines, range-delta undo) | `rune/src/edit*`, `text/*`, PLAN §4.6, research/32 items 1 and 10 | large: weeks of work in the text engine; the authors have it as a plan |
| Linux video import (dmabuf/VAAPI/Vulkan external memory) | `rune/src/native_surface` | large: ~1 to 2 k lines plus wgpu-hal Vulkan external memory plumbing; decode itself is the app's job (`ffmpeg`/`gstreamer`) because `Player` is macOS/Windows only |
| CPU/software renderer without Vulkan | `rune-ref`, `render.rs` | large: wire the instance stream, glyph atlas, image pages, layers, blur and effects into a scalar/SIMD rasteriser; `rune-ref` is only an oracle (1.3 k lines) |
| dirty rects, draw-call/instance stats, GPU time in the window path | `render.rs`, `window/*` | see DEBUG.md: stats are small, damage tracking is large |
| slider, range slider, spin, date, colour picker, plot, docking, virtual keyboard | `rune-kit` | each is a new component; the slider is ~25 lines (see `src/form.rs`), docking and a date picker are days |
| hot launcher with a path dependency on the Rune workspace | `scripts/rune-dev` (`mirror_overrides`) | ~30 lines of Python to apply `staged_workspace` to path-dep workspaces too |

## Deliverables

- Code: `src/` (`main.rs`, `harness.rs`, `debug.rs`, `form.rs`, `idle.rs`, `video.rs`, `list.rs`, `editor.rs`, `widgets.rs`, `tests.rs`), `Cargo.toml`, `hot-demo/` (separate crate for hot patching).
- Docs: `WIDGETS.md`, `TESTING.md`, `DEBUG.md`, `LIVE.md`, this `REPORT.md`.
- Results: `spikes/results/rune-*.json|png` (names: `idle-{a,b}`, `idle-focused-{a,b}`, `video-<n>x<res>p<fps>-{a,b,c}`, `video-{bgra,nv12}-*`, `list-{table,raw}-1M-{a,b,c}`, `editor-{stock,virtual}-*`, `widgets`, `*-debug-overlay`).
- Scratch scripts (gitignored): `tmp/bench_all.sh`, `tmp/bench2.sh`, `tmp/bench3.sh`, `tmp/bench4.sh`, `tmp/editor_sizes.sh`, `tmp/hot_start.sh`, `tmp/hot_measure.sh`, `tmp/gen_tables.py`.
- No git commits were made. A mistake to report: early on I ran `pkill -x dx` (exact name match) to stop my own hot-patch tool, which could also have killed another agent's `dx` if one was running at that moment (a `dx` from the gpui spike was seen running a few minutes later, started after that command).
