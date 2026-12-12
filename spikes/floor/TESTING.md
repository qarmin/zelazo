# TESTING.md - headless testing of the floor spikes

Everything below runs with no window server and no GPU: wgpu renders to an offscreen texture on lavapipe (software Vulkan) and reads it back; the CPU path renders into plain memory (the same retained `u32` store that softbuffer is fed from). The scripted check is `scripts/headless_check.sh`.

```
cd spikes/floor && scripts/headless_check.sh
```

It builds release, renders 9 PNGs into `tmp/headless/`, and compares them with `spikes/tools/compare.sh` (ImageMagick `compare -metric AE -fuzz N%`, prints `diff_pixels total_pixels percent`, writes `<b>.diff.png`). Exit code 1 if a check fails.

## wgpu offscreen render to PNG (working code: `src/gpu.rs::render_offscreen`, `src/main.rs::screenshot`)

```rust
let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
let (adapter, device, queue) = gpu::request_device(&instance, None);          // no surface, lavapipe is picked when there is no GPU
let renderer = Renderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, kind, w, h, &tiles, (1600, 900));
renderer.upload(&queue, stream, ring_index, &rgba, &frame_set);               // same write_texture path as the windowed run
let pixels = gpu::render_offscreen(&device, &queue, &renderer, 1600, 900);    // RENDER_ATTACHMENT|COPY_SRC texture,
                                                                                // copy_texture_to_buffer (rows padded to 256 B), map_async, poll(wait), unpad
png_out::write_rgba(path, 1600, 900, &pixels)?;
```

CLI: `FLOOR_FORMAT=rgba|i420|nv12 spike-floor --scenario video --streams 4 --res 1080 --screenshot out.png` (the flag is `spike_common::Args::screenshot`). Works with `DISPLAY` unset. The windowed binary and the offscreen path share `Renderer`, so the pipeline, shader and upload code under test are the real ones; only the surface is replaced.

## CPU path dump

`FLOOR_CPU_MODE=nearest|rows|fir-bilinear|fir-box floor-cpu --scenario video --streams 4 --res 1080 --screenshot out.png` scales into the store and writes it as PNG; `floor-cpu --scenario idle [--debug-overlay] --screenshot out.png` renders the damage-demo scene (with the overlay the script is advanced 6 steps and the last frame's tint/HUD is included) and prints the hit-test dump. For a real softbuffer buffer dump, `Presenter::present` takes the overlay closure with `&mut [u32]` access to the actual buffer: store the slice there to PNG with `present::xrgb_to_rgba` to capture exactly what was handed to the X server.

## Comparisons performed (see REPORT.md for the measured numbers)

| check | expectation |
|---|---|
| wgpu rgba vs wgpu i420 | nearly equal (limited-range BT.601 round trip, 4:2:0 chroma), small AE percent at 3% fuzz |
| wgpu i420 vs wgpu nv12 | identical (same data, different plane packing) |
| wgpu rgba vs cpu nearest | small difference (bilinear minification vs nearest sampling) |
| cpu nearest vs cpu rows | identical (same algorithm, different loop) |
| cpu fir-bilinear vs wgpu rgba | small difference |
| negative control (video vs idle scene) | must FAIL the equality, proves the comparison is not vacuous |

## What works / does not

- Works headless: wgpu offscreen on lavapipe (no X, no Wayland, no `DISPLAY`), readback, PNG, compare, CPU-path rendering, hit-test dump (text assertion by node name: the dump lists node name, rect and whether it receives input or is covered).
- Not covered: the real present path (swapchain / X11 shm put) is only exercised by the windowed run under Xvfb (`scripts/run_bin.sh`, which also saves an `import -window root` screenshot); simulated input is limited to what Xvfb can inject (`xdotool`, not installed here), the floor has no widget tree to query by label, only the scene node names.
- Pixel tests are only reproducible per rasteriser: lavapipe and a real GPU will differ at edges of the bilinear filter, so the fuzz percentage matters; the CPU path is bit-exact deterministic (nearest, rows) and is the better golden-image source.

## Measured (warm, release build, shared machine)

`scripts/headless_check.sh`: 9 images rendered in 2.3 s, whole script (including 7 ImageMagick compares) 5.8 s. Results of the last run:

```
PASS wgpu rgba vs wgpu i420 (colour conversion in shader): 1160 1440000 0.0806%     (fuzz 3%)
PASS wgpu i420 vs wgpu nv12 (must be identical): 0 1440000 0.0000%
PASS wgpu rgba vs cpu nearest (filter differs): 9008 1440000 0.6256%               (fuzz 3%)
PASS cpu nearest vs cpu rows (must be identical): 0 1440000 0.0000%
PASS cpu fir-bilinear vs wgpu rgba (both bilinear-ish): 16482 1440000 1.1446%      (fuzz 3%)
PASS negative control (video vs idle scene must differ): 1440000 1440000 100.0000%
PASS hit-test dump has a winner: z=26 tooltip 760, 380 200x60 RECEIVES INPUT
```

`cargo test` in this crate runs one unit test (YUV round trip, `src/yuv.rs`); the image comparisons live in the script because they need the release binaries and ImageMagick.
