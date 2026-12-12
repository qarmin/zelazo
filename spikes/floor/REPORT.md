# Floor spike REPORT

"Floor" = what the hard workloads cost when no toolkit is in the way (winit + wgpu, winit + softbuffer, own code), plus the compile cost of assembling an own UI core from ecosystem crates. Package `spike-floor`, bins `spike-floor` (wgpu) and `floor-cpu` (softbuffer + own scaling / tiny-skia). All facts below were measured on this machine; no real GPU exists here, so every "GPU" number is wgpu on llvmpipe (Mesa lavapipe, LLVM 21.1.8, 256-bit, Vulkan backend, 24 logical cores) and is a CPU number.

## Machine caveats

- No GPU. wgpu picked `Vulkan on llvmpipe (LLVM 21.1.8, 256 bits)`, present mode Immediate, surface Bgra8Unorm. "GPU" CPU% is mostly llvmpipe worker threads (106-130 threads in the process) and is NOT visible in the per-frame ms (which only cover the calling thread).
- The machine was shared with other agents compiling and benchmarking. Load average is recorded per run (1-minute loadavg at start/end, max shown). Runs with load above about 12 were moved to `spikes/results/floor-*-loaded.json` and repeated; the tables only contain the repeated runs, some of which still show load up to 16 (flagged in the load column). Two runs per configuration (r1, r2) are kept. Benchmarks took the shared `/tmp/zelazo-bench.lock`.
- X11 only (Xvfb 1920x1200, window 1600x900 at scale 1.0). Softbuffer under X11 uses shm; `Buffer::age()` was 0 for the first frame and 1 afterwards (single buffer reused, so damage history of 0 extra frames is needed in practice).
- Frame sources are the shared `spike_common` ring (8 pre-rendered frames, Arc clone per frame, effectively free). No decoding is included. All streams of a run tick at the same phase, so one redraw handles all streams at once.
- Both video binaries redraw only when some stream has a new sequence number (wake every 2 ms, `ControlFlow::WaitUntil`), so "frames" = 30 per second for 30 fps streams. Presented/produced above 99% unless load interfered (see the tables).
- No fps text overlay in the video scenario (the floor has no text stack); that is the only deviation from the SPEC video scenario.
- 4k streams are drawn into tiles of 800x450 (4 streams) or 1600x900 (1 stream), 1080p into 533x300 for 9 streams; tiles stretch to fill their grid cell (no letterboxing).

## Commands

```
cd spikes/floor && cargo build --release
scripts/bench_matrix.sh          # whole video matrix, results in spikes/results/floor-<name>.json, log tmp/bench.log (loads)
scripts/bench_bands.sh           # FIR threading variants
scripts/run_bin.sh floor-cpu idle-damage-r1 --scenario idle --duration-secs 10      # one run (Xvfb + screenshot), like tools/run_scenario.sh but selects the bin
FLOOR_FORMAT=i420 scripts/run_bin.sh spike-floor x --scenario video --streams 4 --res 4k --fps 30 --duration-secs 10
FLOOR_CPU_MODE=fir-bilinear FLOOR_THREADS=1 scripts/run_bin.sh floor-cpu x --scenario video --streams 4 --res 4k --fps 30 --duration-secs 10
python3 -I scripts/tables.py     # regenerates the tables below
stack/measure.sh <project>...    # Part B
scripts/headless_check.sh        # see TESTING.md
```

Knobs (env, because the CLI contract has no room for them): `FLOOR_FORMAT=rgba|i420|nv12` (wgpu upload format), `FLOOR_PRESENT=fifo|mailbox` (default Immediate), `FLOOR_CPU_MODE=nearest|rows|fir-nearest|fir-bilinear|fir-box`, `FLOOR_THREADS=n` (rayon pool), `FLOOR_BANDS=n` (own row bands per tile, default = threads), `LP_NUM_THREADS` (llvmpipe). `--backend cpu` on `spike-floor` and `--backend gpu` on `floor-cpu` exit with code 3; `list|editor|widgets` scenarios exit 3 in both (not part of the floor); `idle` exists only in `floor-cpu`.

## Part A - video floor

### What was implemented

- `spike-floor` (src/main.rs, src/gpu.rs): winit 0.30 + wgpu 30 (Vulkan/lavapipe). One pipeline, one bind group and one uniform rect per stream, one render pass with a 4-vertex triangle strip per stream, linear sampler, no mipmaps. Upload = `queue.write_texture` per plane, called only when the stream's sequence number changed (`rec.presented(i)` there). Three upload layouts: `rgba` (Rgba8Unorm, 33.2 MB per 4k frame, 8.3 MB per 1080p frame), `i420` (R8 Y + two half-size R8 U/V textures, BT.601 limited range converted in the fragment shader, 12.4 MB per 4k frame, 3.1 MB per 1080p), `nv12` (R8 Y + half-size Rg8 interleaved UV, same bytes as i420). Planes are produced once up front from the ring frames (rayon, BT.601, 2x2 chroma average), so conversion cost is not in the numbers (a real player gets planes from the decoder). `frame_begin/end` cover all write_texture calls of new frames + surface acquire + encode + submit + present call; the extra note `acquire_encode_submit_present_ms_mean` splits out the non-upload part.
- `floor-cpu` (src/bin/floor-cpu.rs, src/scale.rs, src/present.rs): winit 0.30 + softbuffer 0.4 (X11 shm). Each stream owns a `TileScaler` that scales the newest RGBA frame into a per-tile u32 scratch (0x00RRGGBB, so the RGBA to XRGB swizzle is included in every scaler); changed tiles are copied into a retained full-window store, the damaged rects (plus those of the previous `age - 1` frames, from `Buffer::age()`) are copied into the softbuffer buffer, and `present_with_damage` is called with the changed tiles only. Scalers: `nearest` (plain scalar loop with per-pixel integer division, deliberately naive), `rows` (precomputed x map, `u32` row slices, iterator loops without bounds checks, written to be auto-vectorisable; the generated code was not inspected), `fir-nearest`, `fir-bilinear` (convolution, support scaled with the ratio so it antialiases), `fir-box` (all from `fast_image_resize` 6.1 on U8x4). Threading = rayon pool of `FLOOR_THREADS`, each tile split into `FLOOR_BANDS` horizontal bands (source crop for FIR). `frame_begin/end` cover scaling + store copy + buffer copy + present call; notes give `scale_ms_mean_per_tile_frame`, `store_to_buffer_copy_ms_mean` and `present_ms_mean` (about 0.005 ms: X11 shm put is asynchronous, X server time is not in these numbers).
- Both bins implement `--screenshot out.png` (headless render of one composed frame, see TESTING.md).

### Full numbers (10 s runs, two runs each)

Columns "upload or scale ms per stream-frame" are per new frame of one stream (GPU: write_texture calls only; CPU: scaling of one tile, not including the store copy). "frame cpu ms" is per redraw (all streams updated in that tick).

#### wgpu on llvmpipe (spike-floor), names: gpu-<upload format>-<streams>x<res>[-lp4 = LP_NUM_THREADS=4]

| config | process CPU % of one core (r1 / r2) | frame cpu ms mean (r1 / r2), p95 of r2 | presented/produced, all streams (r1 / r2) | upload (gpu) or scale (cpu) ms per stream-frame (r1 / r2) | load1 max during run (r1 / r2) | peak RSS MiB |
|---|---|---|---|---|---|---|
| gpu-i420-1x1080p30 | 92.6 / 92.2 | 2.75 / 2.23, 2.43 | 301/303 / 301/302 | 0.34 / 0.26 | 9 / 3 | 226 |
| gpu-i420-1x4k60 | 224.3 / 212.2 | 3.81 / 3.92, 4.68 | 600/605 / 601/605 | 0.94 / 0.98 | 12 / 3 | 514 |
| gpu-i420-4x1080p30-lp4 | 70.1 / 69.5 | 7.37 / 7.11, 8.05 | 1201/1216 / 1202/1208 | 0.28 / 0.26 | 16 / 7 | 253 |
| gpu-i420-4x1080p30 | 111.3 / 113.0 | 4.73 / 4.12, 4.64 | 1204/1212 / 1204/1208 | 0.32 / 0.27 | 8 / 4 | 253 |
| gpu-i420-4x4k30 | 161.4 / 154.2 | 10.77 / 10.25, 10.79 | 1196/1216 / 1200/1212 | 0.99 / 0.97 | 18 / 3 | 664 |
| gpu-i420-9x1080p30 | 140.4 / 139.0 | 9.16 / 6.96, 7.32 | 2709/2727 / 2700/2718 | 0.34 / 0.27 | 8 / 3 | 335 |
| gpu-nv12-1x1080p30 | 74.2 / 79.9 | 1.92 / 1.97, 2.15 | 301/302 / 301/302 | 0.25 / 0.24 | 5 / 6 | 234 |
| gpu-nv12-4x4k30 | 136.9 / 136.0 | 11.23 / 9.70, 10.11 | 1200/1212 / 1198/1212 | 1.08 / 0.96 | 5 / 8 | 696 |
| gpu-rgba-1x1080p30 | 72.8 / 68.2 | 5.91 / 3.17, 5.65 | 301/302 / 300/303 | 0.85 / 0.70 | 12 / 4 | 215 |
| gpu-rgba-1x4k60 | 234.7 / 215.6 | 9.10 / 6.76, 7.48 | 595/605 / 598/604 | 3.00 / 2.34 | 8 / 3 | 508 |
| gpu-rgba-4x1080p30-lp4 | 70.6 / 64.5 | 10.19 / 9.07, 9.69 | 1200/1208 / 1200/1208 | 0.73 / 0.64 | 12 / 8 | 318 |
| gpu-rgba-4x1080p30 | 120.2 / 110.6 | 8.13 / 7.09, 7.28 | 1201/1208 / 1200/1208 | 0.74 / 0.65 | 11 / 14 | 319 |
| gpu-rgba-4x4k30 | 215.8 / 200.4 | 31.82 / 26.34, 27.55 | 1136/1212 / 1174/1208 | 3.13 / 2.44 | 8 / 4 | 824 |
| gpu-rgba-9x1080p30 | 171.8 / 161.2 | 16.86 / 14.99, 15.86 | 2678/2718 / 2682/2718 | 0.77 / 0.68 | 8 / 5 | 509 |

#### CPU path, 1 thread (floor-cpu), names: cpu-<scaler>-t1-...

| config | process CPU % of one core (r1 / r2) | frame cpu ms mean (r1 / r2), p95 of r2 | presented/produced, all streams (r1 / r2) | upload (gpu) or scale (cpu) ms per stream-frame (r1 / r2) | load1 max during run (r1 / r2) | peak RSS MiB |
|---|---|---|---|---|---|---|
| cpu-fir-bilinear-t1-1x1080p30 | 13.3 / 15.7 | 3.84 / 5.38, 14.27 | 301/301 / 301/301 | 3.44 / 4.77 | 7 / 7 | 103 |
| cpu-fir-bilinear-t1-1x4k60 | 51.9 / 49.6 | 7.82 / 7.40, 8.78 | 600/601 / 600/601 | 7.43 / 7.02 | 4 / 4 | 488 |
| cpu-fir-bilinear-t1-4x1080p30 | 24.1 / 24.2 | 7.43 / 7.53, 8.14 | 1204/1204 / 1204/1204 | 1.68 / 1.70 | 5 / 6 | 133 |
| cpu-fir-bilinear-t1-4x4k30 | 67.2 / 65.2 | 20.82 / 19.99, 21.29 | 1200/1204 / 1199/1204 | 5.04 / 4.85 | 4 / 3 | 498 |
| cpu-fir-bilinear-t1-9x1080p30 | 39.3 / 39.7 | 12.44 / 12.70, 13.75 | 2704/2709 / 2706/2709 | 1.30 / 1.33 | 4 / 5 | 179 |
| cpu-fir-box-t1-1x1080p30 | 11.2 / 11.5 | 3.17 / 3.26, 3.70 | 301/301 / 301/301 | 2.86 / 2.95 | 3 / 3 | 118 |
| cpu-fir-box-t1-1x4k60 | 46.1 / 43.0 | 6.78 / 6.25, 6.75 | 601/601 / 600/601 | 6.43 / 5.88 | 12 / 2 | 496 |
| cpu-fir-box-t1-4x1080p30 | 21.8 / 23.7 | 6.73 / 7.30, 7.76 | 1204/1204 / 1204/1204 | 1.51 / 1.65 | 3 / 2 | 133 |
| cpu-fir-box-t1-4x4k30 | 59.7 / 60.9 | 18.30 / 18.56, 28.63 | 1200/1204 / 1199/1204 | 4.43 / 4.49 | 3 / 3 | 506 |
| cpu-fir-box-t1-9x1080p30 | 35.5 / 37.1 | 11.19 / 11.74, 12.64 | 2706/2709 / 2706/2709 | 1.16 / 1.22 | 2 / 5 | 179 |
| cpu-fir-nearest-t1-4x4k30 | 17.7 / 14.6 | 3.86 / 3.01, 3.56 | 1204/1204 / 1204/1204 | 0.79 / 0.63 | 11 / 6 | 484 |
| cpu-nearest-t1-1x1080p30 | 10.8 / 10.5 | 3.00 / 2.93, 3.23 | 301/301 / 301/301 | 2.62 / 2.67 | 9 / 12 | 118 |
| cpu-nearest-t1-1x4k60 | 28.5 / 25.2 | 3.79 / 3.23, 3.46 | 601/601 / 601/601 | 3.30 / 3.03 | 10 / 3 | 490 |
| cpu-nearest-t1-4x1080p30 | 14.3 / 14.0 | 4.17 / 4.00, 5.48 | 1204/1204 / 1204/1204 | 0.87 / 0.88 | 12 / 3 | 102 |
| cpu-nearest-t1-4x4k30 | 20.8 / 18.4 | 5.03 / 4.19, 4.53 | 1204/1204 / 1204/1204 | 1.07 / 0.94 | 11 / 1 | 491 |
| cpu-nearest-t1-9x1080p30 | 16.7 / 15.1 | 4.98 / 4.31, 4.84 | 2709/2709 / 2709/2709 | 0.47 / 0.43 | 11 / 2 | 119 |
| cpu-rows-t1-1x1080p30 | 9.1 / 7.3 | 2.41 / 1.85, 2.19 | 301/301 / 301/301 | 1.86 / 1.56 | 9 / 2 | 123 |
| cpu-rows-t1-1x4k60 | 20.9 / 19.1 | 2.54 / 2.24, 2.46 | 601/601 / 601/601 | 2.24 / 2.00 | 8 / 7 | 504 |
| cpu-rows-t1-4x1080p30 | 13.7 / 11.0 | 3.96 / 3.07, 3.78 | 1204/1204 / 1204/1204 | 0.79 / 0.64 | 7 / 2 | 111 |
| cpu-rows-t1-4x4k30 | 24.9 / 16.6 | 7.01 / 3.64, 4.14 | 1204/1204 / 1204/1204 | 1.47 / 0.77 | 12 / 3 | 490 |
| cpu-rows-t1-9x1080p30 | 14.2 / 12.9 | 4.10 / 3.64, 4.14 | 2709/2709 / 2709/2709 | 0.37 / 0.34 | 6 / 1 | 124 |

#### CPU path, t8 = FLOOR_THREADS=8 and 8 own bands per tile (for the FIR scalers this nests inside fast_image_resize's own rayon use)

| config | process CPU % of one core (r1 / r2) | frame cpu ms mean (r1 / r2), p95 of r2 | presented/produced, all streams (r1 / r2) | upload (gpu) or scale (cpu) ms per stream-frame (r1 / r2) | load1 max during run (r1 / r2) | peak RSS MiB |
|---|---|---|---|---|---|---|
| cpu-fir-bilinear-t8-1x1080p30 | 102.8 / 105.2 | 5.09 / 5.23, 5.61 | 301/301 / 301/301 | 4.71 / 4.84 | 5 / 3 | 160 |
| cpu-fir-bilinear-t8-1x4k60 | 749.6 / 750.5 | 18.51 / 17.87, 19.35 | 540/602 / 559/601 | 18.10 / 17.44 | 6 / 6 | 547 |
| cpu-fir-bilinear-t8-4x1080p30 | 365.7 / 359.9 | 16.91 / 16.58, 17.38 | 1204/1204 / 1204/1204 | 4.01 / 3.94 | 4 / 3 | 356 |
| cpu-fir-bilinear-t8-4x4k30 | 769.5 / 770.5 | 64.86 / 64.47, 68.11 | 620/1208 / 624/1212 | 15.98 / 15.89 | 7 / 5 | 1319 |
| cpu-fir-bilinear-t8-9x1080p30 | 748.5 / 753.4 | 35.10 / 34.46, 36.69 | 2560/2709 / 2610/2709 | 3.80 / 3.73 | 5 / 4 | 679 |
| cpu-fir-box-t8-4x4k30 | 769.6 / 662.6 | 65.14 / 72.45, 128.78 | 616/1208 / 556/1212 | 16.05 / 17.86 | 9 / 6 | 1319 |
| cpu-nearest-t8-4x4k30 | 41.2 / 32.2 | 3.15 / 2.03, 2.49 | 1204/1204 / 1204/1204 | 0.56 / 0.37 | 11 / 5 | 499 |
| cpu-rows-t8-1x1080p30 | 12.4 / 12.0 | 1.15 / 1.04, 1.48 | 301/301 / 301/301 | 0.79 / 0.73 | 9 / 3 | 117 |
| cpu-rows-t8-1x4k60 | 33.3 / 31.9 | 1.11 / 1.02, 1.37 | 601/601 / 601/601 | 0.87 / 0.78 | 5 / 2 | 489 |
| cpu-rows-t8-4x1080p30 | 21.5 / 21.0 | 1.78 / 1.76, 2.48 | 1204/1204 / 1204/1204 | 0.30 / 0.29 | 6 / 3 | 115 |
| cpu-rows-t8-4x4k30 | 32.0 / 31.3 | 2.06 / 1.97, 2.56 | 1204/1204 / 1204/1204 | 0.38 / 0.36 | 3 / 2 | 493 |
| cpu-rows-t8-9x1080p30 | 36.0 / 25.1 | 5.82 / 1.79, 2.34 | 2709/2709 / 2709/2709 | 0.53 / 0.14 | 11 / 2 | 122 |

#### CPU path, FIR scalers with FLOOR_BANDS=1 (only fast_image_resize's internal rayon split; t4b1 / t8b1 = 4 / 8 pool threads)

| config | process CPU % of one core (r1 / r2) | frame cpu ms mean (r1 / r2), p95 of r2 | presented/produced, all streams (r1 / r2) | upload (gpu) or scale (cpu) ms per stream-frame (r1 / r2) | load1 max during run (r1 / r2) | peak RSS MiB |
|---|---|---|---|---|---|---|
| cpu-fir-bilinear-t4b1-4x4k30 | 161.4 / 160.9 | 15.29 / 15.10, 15.80 | 1200/1204 / 1200/1204 | 3.65 / 3.60 | 4 / 3 | 485 |
| cpu-fir-bilinear-t8b1-1x4k60 | 180.3 / 190.8 | 5.34 / 5.49, 5.85 | 601/601 / 601/601 | 5.00 / 5.12 | 7 / 3 | 488 |
| cpu-fir-bilinear-t8b1-4x4k30 | 304.7 / 307.8 | 16.40 / 16.54, 17.14 | 1200/1204 / 1200/1204 | 3.94 / 3.96 | 8 / 3 | 481 |
| cpu-fir-bilinear-t8b1-9x1080p30 | 204.4 / 195.7 | 11.46 / 10.93, 11.92 | 2706/2709 / 2706/2709 | 1.19 / 1.13 | 6 / 3 | 180 |
| cpu-fir-box-t8b1-1x4k60 | 173.8 / 171.6 | 5.05 / 4.95, 5.50 | 601/601 / 601/601 | 4.66 / 4.55 | 4 / 2 | 490 |
| cpu-fir-box-t8b1-4x4k30 | 302.5 / 297.5 | 15.94 / 15.88, 16.32 | 1200/1204 / 1200/1204 | 3.82 / 3.82 | 5 / 3 | 502 |
| cpu-fir-box-t8b1-9x1080p30 | 199.6 / 194.0 | 11.01 / 10.75, 11.67 | 2706/2709 / 2706/2709 | 1.14 / 1.11 | 4 / 2 | 180 |

Reading guide (headline numbers, from the tables above):

| workload | wgpu rgba | wgpu i420 | wgpu nv12 | cpu nearest/rows (1 thread) | cpu fir-bilinear (1 thread) |
|---|---|---|---|---|---|
| 1 x 1080p30, process CPU % of one core | 68-73 | 92 | 74-80 | 7-11 | 13-16 |
| 4 x 1080p30 | 111-120 | 111-113 | - | 11-14 | 24 |
| 9 x 1080p30 | 161-172 | 139-140 | - | 13-17 | 39-40 |
| 4 x 4k30 | 200-216 | 154-161 | 136-137 | 17-25 | 65-67 |
| 1 x 4k60 | 216-235 | 212-224 | - | 19-28 | 50-52 |

- wgpu upload per stream-frame: 4k RGBA 2.3-3.1 ms (33 MB, about 11-14 GB/s memcpy-class), 4k I420/NV12 about 1.0 ms (12.4 MB); 1080p RGBA 0.65-0.85 ms, 1080p I420/NV12 0.24-0.34 ms. Bytes, not pixels, drive the upload: planar YUV is 2.4-3x cheaper to upload, as expected.
- wgpu frame cpu ms (calling thread only, per redraw): 4 x 4k30 RGBA 26-32 ms of a 33 ms budget (presented 94-97% of produced, i.e. it is on the edge), I420 10-11 ms (99%), NV12 10-11 ms. 9 x 1080p30 RGBA 15-17 ms, I420 7-9 ms. Of the RGBA 4 x 4k30 frame, 16.6-19.4 ms is acquire+encode+submit+present (llvmpipe rasterisation backpressure inside the calling thread), 9.7-12.5 ms is the four uploads.
- Process CPU is far above frame cpu for wgpu because llvmpipe rasterises on its own worker threads (default = one per logical core). `LP_NUM_THREADS=4` for 4 x 1080p30: RGBA 64-70% (default 111-120%), I420 70% (default 111-113%), frame cpu ms rises from about 7-8 to 9-10 (RGBA) / from 4.1-4.7 to 7.1-7.4 (I420). The default thread count burns about 1.7x the CPU for the same output.
- On llvmpipe the I420 path is not cheaper at 1 x 1080p30 (92% vs 70% CPU): the shader does three texture fetches and a matrix per output pixel, in software, and upload savings are small at that size. NV12 (two fetches) lands in between. On a real GPU the colour conversion is free and only the upload saving remains, so this is an llvmpipe artefact, not a result about GPUs.
- CPU path: the cheap scalers do not read all source pixels (nearest reads about one source pixel in five for 4k to 800x450), so they are flat in resolution: 4 x 4k30 costs 17-25% of one core with 3-5 ms per tick on the main thread, about 1 ms per tile-frame. `rows` is 20-40% cheaper than the naive loop at 1080p (1.6-1.9 vs 2.6-2.9 ms for one 1600x900 tile) and about equal at 4k tiles of 800x450 (0.8-1.5 vs 0.9-1.1 ms). Reading every source pixel (proper antialiasing, FIR bilinear/box) costs 4.4-5.0 ms per 4k stream-frame (800x450 tile), 1.2-1.7 ms per 1080p stream-frame in a 533x300 / 800x450 tile and 2.9-4.8 ms for a full 1600x900 tile: 4 x 4k30 = 60-67% of one core, 18-21 ms of each 33 ms tick (all four tiles update in the same tick); 1 x 4k60 = 43-52%; 9 x 1080p30 = 35-40%.
- Threads on the CPU path: `rows` with 8 bands gets the tick time down (4 x 4k30: 2.0 ms vs 3.6-7 ms; 1 x 4k60: 1.0-1.1 vs 2.2-2.5 ms) at roughly 1.3-1.9x the CPU of the single-thread version (31-32% vs 17-25% for 4 x 4k30), i.e. it only helps latency. For `fast_image_resize` the `rayon` feature already parallelises inside `resize`, so my 8 bands nested inside it were a disaster (4 x 4k30: 660-770% CPU, 15.9-16.9 ms per tile, only 51% of frames presented). With `FLOOR_BANDS=1` and an 8-thread pool: 4 x 4k30 = 298-308% CPU for 16.0-16.6 ms per tick (vs 65% CPU and 19-21 ms on one thread), 1 x 4k60 = 172-191% for 5.0-5.5 ms (vs 43-52% and 6.3-7.8 ms). Internal FIR threading buys 20-35% lower latency for 3.5-5x the CPU; not worth it when the single-thread version already fits.
- The `-loaded` runs in `spikes/results/` (load 12-52) show the same ordering with 1.2-3x worse tails, e.g. `cpu-fir-box-t1-4x1080p30-r1-loaded` at load 51 only presented 94% of frames.

### Idle / damage demo (floor-cpu --scenario idle)

| run | frames drawn | process CPU | notes |
|---|---|---|---|
| `idle-damage-r1`, `r2` (10 s, no overlay) | 1 (first frame, full window) | 0.2% / 0.0% (0.020 s / 0.000 s CPU in 10 s) | 2 threads, 18-19 MiB RSS; first frame: 7.6-10.6 ms tiny-skia paint of 26 nodes into a 1600x900 pixmap plus 3.2-4.9 ms store copy into the fresh shm buffer; `Buffer::age()` 0. No caret, no timers: after the first frame the event loop sleeps until the end of the run. |
| `idle-damage-overlay` (10 s, `--debug-overlay`, scripted churn every 250 ms for 4.5 s) | 19 (1 full + 18 churn) | 0.1% | mean draw 0.41 ms per frame (0.03-0.58 ms after the first), mean repainted area 7.0% including the first full frame (1.8% of the window for the 18 churn frames), present call 0.005 ms, store-to-buffer copy 0.29 ms mean |

See DEBUG.md for what the overlay shows.

## Part B - stack compile-cost table

Throwaway projects in `spikes/floor/stack/<name>/` (each with its own `target/`, deleted after measuring; no `Cargo.lock` sharing), edition 2024, profiles as in SPEC (`debug = 0`, deps `opt-level = 1`, release default), global cargo config (clang + mold, `-Wl,--threads=5`), no sccache. `stack/measure.sh <project>...` runs sequentially: `rm -rf target; cargo build` (clean dev), appends `// edit N` to `src/main.rs` and rebuilds (dev edit-rebuild), `cargo build --release` (clean release, run after the dev build so the registry is warm), then sizes. "packages" = `grep -c '^name =' Cargo.lock` (includes every platform's crates, the project itself counted); "crates compiled" = `Compiling` lines of the Linux dev build. Binary sizes are the unstripped binaries from `du -m`. Each project was measured in three passes (the first pass had two build failures from my own code, fixed and re-measured, so skrifa-harfrust and resvg have two passes); the passes happened under different machine load (1-minute loadavg shown), which is the dominant source of variation: use the minimum of the passes as "unloaded" and the spread as the noise.

Each project is a trivial `main` that really calls the crate: winit = open window; softbuffer-winit = window + fill buffer + present; wgpu-winit = window + surface + device + clear pass; tiny-skia = fill a path; vello = wgpu device + `Renderer::new` + `render_to_texture`; vello_cpu = `RenderContext` fill + render to pixmap; parley = `FontContext` + ranged builder + `break_all_lines`; cosmic-text = `FontSystem` + `Buffer` shaping; skrifa-harfrust = parse a font + shape a string; swash = shape context + shape a string; taffy = layout tree with one child; accesskit-winit = window + `accesskit_winit::Adapter` + tree update; resvg = parse an SVG string + render to pixmap; image = png + jpeg encode/decode round trip (`default-features = false`, features `png`, `jpeg`); own-core-gpu = winit + wgpu + vello + parley + taffy + accesskit(+winit) + resvg (adapter, wgpu device, vello render, layout, text layout, SVG render in one window app); own-core-cpu = winit + softbuffer + vello_cpu + parley + taffy + accesskit(+winit) (window, adapter, vello_cpu render copied into softbuffer, layout, text layout).

### Stack table

| project | packages in Cargo.lock | crates compiled (dev) | clean dev s (passes) | clean release s (passes) | dev edit-rebuild s (passes) | dev bin MB | release bin MB | target MB dev / after release | 1-min load at dev build, per pass |
|---|---|---|---|---|---|---|---|---|---|
| winit | 184 | 75 | 11.6 / 14.8 / 10.4 | 11.8 / 14.2 / 11.1 | 0.2 / 0.2 / 0.2 | 7 | 5 | 278 / 565 | 12 / 20 / 13 |
| softbuffer-winit | 203 | 86 | 12.2 / 13.0 / 11.0 | 12.8 / 14.9 / 11.5 | 0.3 / 0.4 / 0.2 | 8 | 5 | 310 / 631 | 15 / 21 / 13 |
| wgpu-winit | 256 | 120 | 21.0 / 28.3 / 30.0 | 20.5 / 20.9 / 27.6 | 0.3 / 0.5 / 0.3 | 16 | 12 | 578 / 1173 | 15 / 27 / 18 |
| tiny-skia | 19 | 18 | 2.1 / 1.8 / 1.7 | 2.3 / 2.0 / 2.0 | 0.1 / 0.1 / 0.1 | 1 | 1 | 19 / 37 | 8 / 16 / 7 |
| vello | 150 | 89 | 21.7 / 21.7 / 20.2 | 19.9 / 23.1 / 18.4 | 0.2 / 0.3 / 0.2 | 13 | 11 | 446 / 961 | 21 / 24 / 19 |
| vello_cpu | 42 | 41 | 10.8 / 12.6 / 9.6 | 10.7 / 12.0 / 8.6 | 0.1 / 0.1 / 0.1 | 4 | 2 | 123 / 249 | 11 / 17 / 7 |
| parley | 79 | 57 | 9.8 / 12.4 / 9.5 | 8.8 / 11.9 / 8.5 | 0.2 / 0.2 / 0.2 | 4 | 3 | 167 / 339 | 13 / 21 / 12 |
| cosmic-text | 43 | 43 | 10.7 / 13.1 / 9.8 | 12.0 / 13.1 / 10.1 | 0.1 / 0.1 / 0.1 | 4 | 3 | 146 / 297 | 11 / 19 / 8 |
| skrifa-harfrust | 22 | 22 | 13.1 / 11.5 | 12.0 / 10.6 | 0.1 / 0.1 | 3 | 3 | 136 / 283 | 21 / 7 |
| swash | 14 | 14 | 10.0 / 8.6 / 8.0 | 9.0 / 12.7 / 8.3 | 0.1 / 1.7 / 0.1 | 1 | 1 | 67 / 136 | 8 / 15 / 6 |
| taffy | 12 | 5 | 2.0 / 1.8 / 1.8 | 3.4 / 3.0 / 3.1 | 0.2 / 0.2 / 0.2 | 5 | 2 | 37 / 63 | 7 / 17 / 7 |
| accesskit-winit | 254 | 148 | 24.4 / 24.0 / 23.3 | 20.8 / 19.5 / 18.2 | 0.3 / 0.3 / 0.3 | 14 | 10 | 495 / 1040 | 18 / 24 / 23 |
| resvg | 68 | 64 | 11.3 / 9.9 | 9.5 / 9.4 | 0.1 / 0.1 | 7 | 6 | 134 / 269 | 22 / 12 |
| image | 21 | 20 | 5.1 / 7.1 / 4.8 | 6.8 / 7.5 / 5.6 | 0.1 / 0.1 / 0.1 | 2 | 2 | 57 / 112 | 9 / 15 / 7 |
| own-core-cpu | 335 | 219 | 30.8 / 58.3 / 31.3 | 26.3 / 43.5 / 22.5 | 0.5 / 2.0 / 0.4 | 24 | 14 | 762 / 1569 | 19 / 40 / 18 |
| own-core-gpu | 403 | 275 | 35.8 / 41.4 / 31.0 | 33.5 / 30.4 / 27.8 | 0.8 / 0.6 / 0.5 | 37 | 25 | 1059 / 2220 | 23 / 40 / 18 |

Notes on the table:

- Dev edit-rebuild is almost meaningless for trivial mains: it is a one-function crate relink (0.1-0.8 s, 2 s for own-core-cpu under load 40; incremental + mold); a real UI crate will be dominated by its own code. The number does show that linking even 275 crates (own-core-gpu, 37 MB dev binary) costs under a second.
- Cargo.lock package counts are inflated by other platforms' backends (winit alone has 184 packages in the lock but compiles 75 on Linux). Use "crates compiled".
- Clean-build cost summary (unloaded passes): winit 10-12 s; wgpu adds about 10 s on top of winit (wgpu-winit 21-30 s); vello adds about 0 on top of wgpu (vello alone, 89 crates compiled: 20-22 s, includes wgpu); vello_cpu 10-12 s; parley (+fontique, ICU4X data crates) 10 s, cosmic-text 10 s, skrifa+harfrust 12 s, swash 8-10 s; taffy 2 s; tiny-skia 2 s; accesskit+accesskit_winit+winit 23-24 s (the zbus/async stack on Linux: 148 crates compiled vs 75 for winit alone); resvg+usvg 10 s; image png+jpeg 5-7 s.
- Own core GPU variant: 275 crates, clean dev 31-41 s, clean release 28-34 s, 1.06 GB target after the dev build (2.2 GB after dev + release). Own core CPU variant: 219 crates, clean dev 31 s, clean release 22 s, 0.76 GB (1.57 GB). Under heavy load (40) the same builds took 41-58 s dev. The winit window + accesskit platform stack is already about half of the CPU variant.
- Release-mode binaries here are not stripped and have `debug = 0`; sizes are 14 MB (own-core-cpu) and 25 MB (own-core-gpu) before stripping.
- Licenses: `cargo tree -e normal` of `spike-floor` (181 unique package-versions): everything is MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, Unlicense OR MIT, or combinations (e.g. `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`); nothing copyleft, no MPL. The own-core-gpu tree additionally has the ICU4X crates under Unicode-3.0 (permissive, parley dependency).

## Floor-versus-toolkit interpretation notes

What the floor says is achievable at 4 x 4k30 (same 4 streams, 1600x900 window):

- On CPU with no GPU at all: 17-25% of one core with nearest sampling (about 1 ms per 4k stream-frame, 3-5 ms per tick), 60-67% of one core (18-21 ms per 33 ms tick, single thread) with a properly antialiasing downscale (fast_image_resize bilinear/box, 4.4-5.0 ms per tile). So a fallback that cannot use the GPU can show four 4k30 streams on one core with room to spare if it (a) uses a SIMD resizer or a nearest sampler, (b) damages only the changed tiles, (c) never converts or copies full 4k frames more than once. A single extra full-frame copy of 33 MB costs about 2.5-3 ms (the measured write_texture upload cost on this machine), so four streams at 30 fps spend about 0.3 s per second per extra copy: toolkits that clone an `Arc<[u8]>` into a `Vec`, re-wrap it as an "image handle" and re-upload it pay that per copy and per stream.
- On llvmpipe (software Vulkan, all cores): RGBA works but sits at 200-216% of CPU (26-32 ms per tick on the main thread, 94-97% presented); planar I420/NV12 cuts that to 136-161% CPU and 10-11 ms per tick, i.e. the same texture path with a quarter of the bytes. A toolkit whose GPU-path video support is RGBA-only is more expensive than this floor by at least that much on any renderer that is bandwidth-limited; on a real GPU the shader conversion is free and the 33 vs 12 MB upload is the whole difference (real PCIe/UMA bandwidth was not measured here and cannot be inferred from llvmpipe).
- A toolkit's per-stream overhead should be compared with: GPU path about 0.25-0.34 ms (1080p planar) to 2.3-3.1 ms (4k RGBA) per stream-frame for upload and about 4-5 ms per tick total for 4 x 1080p30; CPU path 0.3-0.9 ms per 1080p tile and about 1 ms per 4k tile (nearest) or 1.1-5 ms (convolution). Anything in the same range is at the floor; a toolkit that is 5-10x above is paying for its own copies, re-decodes or full-window repaints.
- Damage-limited repaint is nearly free in an own core: the idle demo draws 1 frame then costs 0.0-0.2% CPU for 10 s, churn frames cost 0.03-0.6 ms to paint and 0.3 ms to copy, `present_with_damage` is a 0.005 ms call.
- What the floor does not cover: decode, colour management, vsync-paced presentation (Immediate present mode was used), real GPU, Wayland (softbuffer and wgpu on Wayland have different damage/age semantics), text and widget rendering on top of the video, fps overlay.

Building an own UI core from the ecosystem (Part B): the whole pile compiles in about 30-40 s clean dev on this 24-core machine with mold; the unusual cost is not compile time but the number of crates (219-275 compiled, 335-403 lock packages), of which winit's backends plus accesskit's zbus stack are about half. vello_cpu, parley, cosmic-text, taffy, tiny-skia, resvg are each 2-12 s clean. Edit-rebuild cost depends entirely on your own code, not on the dependency set (links in about a second).

## Surprises

- Everything compiles fast: own-core-gpu clean dev builds in 31 s (275 crates) on 24 cores with mold; wgpu is the most expensive single piece (+10 s over winit), vello adds nothing noticeable on top of it.
- `accesskit_winit` costs as much as wgpu (148 crates, 24 s with winit) because of the Linux zbus/async stack.
- fast_image_resize's `rayon` feature silently parallelises `resize`; nesting my own banding inside it made 4 x 4k30 use 770% CPU and drop half the frames, while one thread handles it at 65%.
- Multithreading the cheap CPU scalers barely matters; the naive nearest loop with a division per pixel (`nearest`) is only 1.3-1.9x slower than the vectorisable `rows` loop, because nearest touches few source pixels.
- llvmpipe: the default thread count (one per logical core) burns about 1.7x the CPU of `LP_NUM_THREADS=4` for 4 x 1080p30 with only 1.2-1.7x better frame latency; and the per-frame CPU time measured by the app is a small fraction (7-40%) of the process CPU, so frame-time metrics alone hide most of the cost on software GPUs.
- On llvmpipe the planar YUV shader is slower than RGBA at small sizes (1 x 1080p30: 92% vs 70% CPU) and only wins when bytes dominate (4k).
- wgpu 30 API differences from older tutorials: `InstanceDescriptor::new_without_display_handle()`, `get_current_texture()` returns an enum `CurrentSurfaceTexture`, presenting is `queue.present(texture)`, `PipelineLayoutDescriptor` takes `Option<&BindGroupLayout>` and `immediate_size`, `RenderPipelineDescriptor` has `multiview_mask`, `get_mapped_range()` returns a `Result`.
- softbuffer on X11 reports `age() == 1` after the first frame (a single reused shm buffer), so damage-history bookkeeping is almost free; `present_with_damage` returns in 5 microseconds because the X server's work is asynchronous and not visible to the app.
- Trivial-main edit rebuilds are 0.1-0.8 s (link-bound), confirming that compile iteration time in a real project will be dominated by the project's own crates, not the dependency set.
- Disk: `spikes/floor/target` is 740 MB (release only, after all runs); stack projects were deleted after measurement (largest: own-core-gpu 1.06 GB dev, 2.2 GB dev + release).

## Files

- `spikes/floor/src/main.rs`, `src/gpu.rs` (wgpu), `src/bin/floor-cpu.rs`, `src/scale.rs`, `src/present.rs`, `src/scene.rs`, `src/overlay.rs`, `src/yuv.rs`, `src/layout.rs`, `src/run.rs`, `src/png_out.rs`
- `spikes/floor/scripts/` (`run_bin.sh`, `bench_matrix.sh`, `bench_bands.sh`, `headless_check.sh`, `summarize.py`, `tables.py`), `spikes/floor/stack/measure.sh` and the 16 throwaway projects
- `spikes/results/floor-*.json|png` (video matrix, idle, `-loaded` repeats), `spikes/results/floor-stack.tsv` (raw Part B rows incl. the two failed first rows of resvg and skrifa-harfrust)
- `spikes/floor/TESTING.md`, `DEBUG.md`
