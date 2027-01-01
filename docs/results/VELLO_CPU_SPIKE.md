# vello_cpu against tiny-skia (CPU rasterizer spike)

Facts only; the decision is item 30 in `DECISIONS.md`. The spike is `spikes/vello_cpu_vs_tiny_skia/` (standalone crate outside the workspace, no framework crate was changed).

## What was measured

- vello_cpu 0.5.0 (vello_common 0.5.0, peniko 0.6.1, kurbo 0.13.1, fearless_simd 1.3.0) against tiny-skia 0.12.0 (features `std`, `simd`, `force_hq_pipeline = true` as in `zelazo-raster-cpu`).
- Machine: AMD Ryzen 9 7900 (24 threads, AVX2 and AVX-512), rustc 1.100.0, release profile (no LTO), clang + mold. There is no Cortex-A9 here: the weak-device columns are a proxy (scalar code on x86_64), not a measurement of such a device.
- Canvas 640x400 opaque white, premultiplied RGBA8. Each primitive is a scene of 15-60 shapes (see `src/skia.rs` and `src/vello.rs`, the two implementations are line by line the same: same f32 geometry, same colors). Glyphs are Noto Sans Regular outlines from `crates/zelazo-text/fonts` through skrifa, drawn as paths by both (vello's own `glyph_run` and its experimental glyph cache are not used).
- Time: the whole frame (vello_cpu: `reset`, recording, `flush`, `render_with` into a reused pixmap and `Resources`; tiny-skia: `fill` plus drawing), minimum of at least 7 runs and up to 1.2 s after 2 warm-up runs. Three full runs gave the same minima within 5 percent; the table has the best of the three.
- "vello_cpu" is `Level::new()` (here AVX-512), `OptimizeSpeed` (u8 pipeline), no multithreading (the `multithreading` feature is off by default and `num_threads` is 0). "scalar" is tiny-skia built without its `simd` feature against vello_cpu forced to `Level::fallback()`. "4 workers" is the `multithreading` feature with `num_threads` 4. "f32 pipeline" is `RenderMode::OptimizeQuality`.
- Differences are over the 4 premultiplied bytes of each pixel, vello_cpu (best level) against tiny-skia, PNGs of both and of the difference (red, 16x amplified) are in `tmp/spikes/vello/` after `just run`.

## Time per frame, ms (min of runs)

| primitive | tiny-skia ms | vello_cpu ms | vello / skia | tiny-skia scalar ms | vello_cpu scalar ms | vello / skia scalar | vello_cpu 4 workers ms | vello_cpu f32 pipeline ms |
|---|---|---|---|---|---|---|---|---|
| rrect_fill | 0.696 | 0.146 | 0.21 | 1.915 | 0.308 | 0.16 | 0.116 | 0.596 |
| border_1px_ring | 0.701 | 0.223 | 0.32 | 1.239 | 0.487 | 0.39 | 0.112 | 0.642 |
| border_2px_ring | 0.723 | 0.223 | 0.31 | 1.260 | 0.504 | 0.40 | 0.116 | 1.167 |
| border_1px_stroke | 0.536 | 0.284 | 0.53 | 1.258 | 0.478 | 0.38 | 0.153 | 1.311 |
| border_2px_stroke | 0.829 | 0.285 | 0.34 | 1.360 | 0.489 | 0.36 | 0.131 | 0.827 |
| rect_axis_aligned | 0.446 | 0.067 | 0.15 | 1.687 | 0.183 | 0.11 | 0.065 | 0.550 |
| rect_rotated_30deg | 1.034 | 0.133 | 0.13 | 2.544 | 0.311 | 0.12 | 0.127 | 0.574 |
| glyphs_13px | 2.677 | 0.759 | 0.28 | 4.086 | 1.280 | 0.31 | 0.305 | 1.195 |
| glyphs_64px | 0.672 | 0.174 | 0.26 | 1.108 | 0.351 | 0.32 | 0.130 | 0.605 |
| clip_rrect_path | 0.774 | 0.157 | 0.20 | 1.714 | 0.311 | 0.18 | 0.135 | 0.593 |
| clip_alpha_mask | 0.828 | 0.424 | 0.51 | 2.041 | 0.704 | 0.34 | 0.195 | 0.938 |
| gradient_linear | 0.834 | 0.161 | 0.19 | 2.630 | 0.322 | 0.12 | 0.091 | 0.602 |
| gradient_radial | 1.299 | 0.186 | 0.14 | 3.067 | 0.362 | 0.12 | 0.092 | 0.620 |
| gradient_conic | - | 0.238 | - | - | 0.573 | - | 0.115 | 0.676 |
| image_bilinear | 1.705 | 0.493 | 0.29 | 3.971 | 1.185 | 0.30 | 0.256 | 1.126 |
| image_nearest | 0.789 | 0.199 | 0.25 | 2.280 | 0.374 | 0.16 | 0.159 | 0.637 |
| image_rotated_bilinear | 1.743 | 0.666 | 0.38 | 4.012 | 1.807 | 0.45 | 0.444 | 1.167 |
| shadow_blur | 9.946 | 1.571 | 0.16 | 11.786 | 2.467 | 0.21 | 0.452 | 2.027 |
| scene_full_frame | 4.377 | 1.091 | 0.25 | 7.702 | 1.903 | 0.25 | 0.422 | 1.509 |
| scene_damage_96x48 | 0.158 | 0.038 | 0.24 | 0.237 | 0.061 | 0.26 | 0.054 | 0.046 |

Not supported: conic (sweep) gradients in tiny-skia (vello_cpu has `Gradient::new_sweep`); `shadow_blur` for tiny-skia is a rectangle drawn plus a separable Gaussian written for the spike (`src/blur.rs`, tiny-skia has no blur), for vello_cpu it is `fill_blurred_rounded_rect` (analytic); `scene_damage_96x48` repaints a 96x48 region (cells and glyphs culled by bounds) into a 96x48 pixmap and copies the rows into the frame, `scene_full_frame` is 60 rounded cards with fill and 1 px ring plus 22 lines of 13 px text.

Multithreading is a loss at this size with one worker (`multithreading` feature, 1 worker: `rrect_fill` 0.181 ms against 0.146 ms without it) and a gain with 4 workers on big scenes (`scene_full_frame` 0.422 ms against 1.091 ms), not on small ones (`scene_damage_96x48` 0.054 ms against 0.038 ms).

## Pixel differences between the two outputs

| primitive | max diff | mean diff | pixels with diff > 2 |
|---|---|---|---|
| rrect_fill | 42 | 0.2658 | 9919 |
| border_1px_ring | 53 | 0.6441 | 19452 |
| border_2px_ring | 53 | 0.6288 | 19487 |
| border_1px_stroke | 84 | 0.3521 | 8388 |
| border_2px_stroke | 28 | 0.4866 | 18037 |
| rect_axis_aligned | 2 | 0.0181 | 0 |
| rect_rotated_30deg | 12 | 0.0885 | 7498 |
| glyphs_13px | 55 | 1.3927 | 33418 |
| glyphs_64px | 66 | 0.4048 | 10776 |
| clip_rrect_path | 42 | 0.2243 | 8422 |
| clip_alpha_mask | 39 | 0.2445 | 7768 |
| gradient_linear | 1 | 0.1679 | 0 |
| gradient_radial | 1 | 0.0969 | 0 |
| gradient_conic | - | - | - |
| image_bilinear | 103 | 0.9271 | 6645 |
| image_nearest | 102 | 0.7821 | 11707 |
| image_rotated_bilinear | 132 | 0.6251 | 6616 |
| shadow_blur | 18 | 2.6734 | 110784 |
| scene_full_frame | 59 | 1.4198 | 47518 |
| scene_damage_96x48 | 59 | 1.4202 | 47521 |


Straight axis-aligned edges and gradients are identical to 1-2 levels; everything with curves differs along edges (different coverage computation), image edges differ because tiny-skia's `draw_pixmap` does not antialias the quad (TS-10) and vello_cpu does, and a few texel-boundary lines differ in nearest sampling (the TS-13 tie). Switching changes every golden screenshot with curved shapes or text.

Accuracy against an analytic reference (`just accuracy`: 16x16 point samples of a true rounded rectangle, 60 non-overlapping fills, error in the three color bytes against the exact blend over white):

| backend | max abs error | mean abs error | pixels with error > 2 | pixels with error > 8 |
|---|---|---|---|---|
| tiny-skia 0.12 | 23 | 0.272 | 8284 | 6062 |
| vello_cpu 0.5 u8 pipeline | 36 | 0.224 | 7615 | 2937 |
| vello_cpu 0.5 f32 pipeline | 36 | 0.220 | 7400 | 2896 |

## Determinism

SIMD levels (`RenderSettings::level`, built from the detected token: `Level::Sse2(..)`, `Sse4_2`, `Avx2`, `Avx512`, and `Level::fallback()` through the `force_support_fallback` feature of fearless_simd), all 20 primitives, bytes of the whole frame against the AVX-512 output (`just determinism`, `cargo test` asserts at most 1):

- 19 of 20 primitives are byte-identical at every level. `border_1px_ring` (a 1 px even-odd ring of 60 rounded rectangles) differs in exactly 1 pixel by 1 level in the scalar fallback, SSE2 and SSE4.2, and is identical in AVX2 and AVX-512.
- aarch64 (`aarch64-unknown-linux-musl` through cargo-zigbuild, run under qemu-user, `just aarch64`): the output hashes of all 20 primitives are identical to x86_64 AVX-512 for both tiny-skia and vello_cpu (NEON level). On aarch64 the NEON level and the scalar fallback differ in `border_1px_ring`, as on x86_64.
- armv7 (32-bit ARM, `armv7-unknown-linux-gnueabihf`, qemu-arm): fearless_simd has no SIMD level for it, vello_cpu runs the scalar fallback. 19 of 20 primitives are identical to x86_64, `border_1px_ring` differs (the same one pixel). tiny-skia is identical on armv7 for all 20.
- Per SIMD level, ms per frame (single thread):

| primitive | fallback | sse2 | sse4.2 | avx2 | avx512 |
|---|---|---|---|---|---|
| rrect_fill | 0.304 | 0.191 | 0.181 | 0.153 | 0.146 |
| border_1px_ring | 0.486 | 0.312 | 0.264 | 0.227 | 0.223 |
| border_2px_ring | 0.505 | 0.318 | 0.268 | 0.231 | 0.224 |
| border_1px_stroke | 0.480 | 0.353 | 0.327 | 0.295 | 0.285 |
| border_2px_stroke | 0.490 | 0.357 | 0.328 | 0.294 | 0.284 |
| rect_axis_aligned | 0.183 | 0.096 | 0.086 | 0.068 | 0.067 |
| rect_rotated_30deg | 0.310 | 0.185 | 0.171 | 0.144 | 0.134 |
| glyphs_13px | 1.275 | 1.054 | 0.902 | 0.813 | 0.755 |
| glyphs_64px | 0.340 | 0.228 | 0.207 | 0.186 | 0.179 |
| clip_rrect_path | 0.308 | 0.199 | 0.186 | 0.165 | 0.158 |
| clip_alpha_mask | 0.687 | 0.582 | 0.547 | 0.452 | 0.427 |
| gradient_linear | 0.322 | 0.167 | 0.167 | 0.156 | 0.163 |
| gradient_radial | 0.361 | 0.207 | 0.208 | 0.177 | 0.186 |
| gradient_conic | 0.573 | 0.388 | 0.361 | 0.258 | 0.237 |
| image_bilinear | 1.205 | 0.722 | 0.626 | 0.569 | 0.493 |
| image_nearest | 0.374 | 0.206 | 0.220 | 0.203 | 0.200 |
| image_rotated_bilinear | 1.817 | 1.115 | 0.897 | 0.773 | 0.664 |
| shadow_blur | 2.488 | 1.916 | 1.721 | 1.691 | 1.551 |
| scene_full_frame | 1.909 | 1.512 | 1.312 | 1.170 | 1.089 |
| scene_damage_96x48 | 0.061 | 0.052 | 0.045 | 0.041 | 0.038 |

Scalar fallback against AVX-512 is 1.6x to 2.8x slower (`rrect_fill` 0.304 against 0.146 ms, `glyphs_13px` 1.275 against 0.755 ms, `scene_full_frame` 1.909 against 1.089 ms).

tiny-skia damage repaint consistency: the 96x48 region repainted into a blanked frame differs from the same region of the full frame by up to 12 levels in tiny-skia (cause not analysed; TS-5 is the known f32 sum problem of translated paths), by 0 in vello_cpu (a second context of the region size, `RenderContext::new_with(96, 48)`, translated by the negative region origin). `cargo test` asserts the vello_cpu equality.

## Cases behind the tiny-skia workarounds (`just workarounds`)

| id | case | tiny-skia 0.12 | vello_cpu 0.5 |
|---|---|---|---|
| TS-1 | corner pixel alpha of a 1 px stroked 10x10 rectangle on whole pixels, miter join (255 = full) | 191 | 255 |
| TS-2 | max byte difference of the same circle without a clip and under a full-canvas clip (tiny-skia: no mask / full mask, default pipeline; vello_cpu: clip path / alpha mask) | 0 (not reproduced with this shape) | 0 / 0 |
| TS-3 | opaque pixels (of 1600) after filling under a clip unbounded in y (+-8e37) | 0 | 1600 |
| TS-8 | alpha ink per row of a 1 px line at 45 degrees (a vertical one is 1.00, the geometric value is 1.41) | 1.00 | 1.42 |
| TS-9 | ms (min of 30) to draw an opaque 640x400 image at its own size on whole pixels (`draw_pixmap` Nearest / `fill_rect` with an image paint) | 1.119 | 0.220 |
| TS-10 | partial-alpha edge pixels of an opaque 40x20 image drawn turned by 30 degrees (0 = jagged) | 0 | 152 |
| TS-11 | rows painted by a non-antialiased rectangle y 2.115 to 15.885 (centres of rows 2-15 are inside; vello_cpu: `set_aliasing_threshold(Some(128))`) | 2-14 | 2-15 |
| TS-12 | pixel (1, 1) inside and (6, 1) outside a left-half mask after a Source (vello_cpu: `Compose::Copy`) fill of blue over red | (0,0,255,255) / (0,0,0,0) | (0,0,255,255) / (255,0,0,255) |

TS-5 (A8 coverage mask of a path in local coordinates) and TS-7 (a large rounded shape under a mask): vello_cpu has no A8 path coverage API that was found (masks are made from pixmaps); a rounded rectangle under an alpha mask (`clip_alpha_mask`) costs 0.424 ms against 0.157 ms through a clip path and 0.146 ms unmasked. TS-6 (simd off by default being a silent loss) does not apply: vello_cpu detects the SIMD level at runtime (`Level::new()`), `Level::try_detect()` returns `None` only without `std`.

## Compile time and binary size

Four one-file programs (`just size`, clean build in an empty target directory, dependencies included, `strip` for the stripped size): baseline (no dependency), one filled circle through tiny-skia, through vello_cpu, through both. `vello_cpu min` is `default-features = false, features = ["std", "u8_pipeline"]` (no text, no png). One run each, so the build times carry a few seconds of noise.

| program | clean build, all cores (24 threads) | clean build, `CARGO_BUILD_JOBS=1` | binary | stripped binary |
|---|---|---|---|---|
| baseline | 0.1 s | 0.1 s | 475008 B | 335448 B |
| tiny-skia (std, simd) | 2.1 s | 8.0 s | 752368 B | 545328 B |
| vello_cpu (default features) | 12.4 s | 66.4 s | 1867080 B | 1219240 B |
| vello_cpu (std, u8_pipeline) | 6.7 s | 21.0 s | 1772032 B | 1163912 B |
| both (default features) | 12.5 s | 54.3 s | 2137968 B | 1426328 B |

Stripped delta of adding vello_cpu: +0.67 MB (default features) or +0.62 MB (no text/png) over tiny-skia alone; both together are +0.88 MB over tiny-skia alone and +1.09 MB over the baseline. The spike as a whole (both rasterizers, skrifa, png, 3 feature variants) builds in 14-16 s on all cores.

## Other facts

- Multithreading needs `flush()` before `render` (a panic otherwise); filters (`push_filter_layer`) panic with multithreading. `Mask` must have the size of the render context, otherwise `push_layer` ignores it silently. Images and `Pixmap` are limited to `u16` sizes (65535) and `from_peniko_image_data` asserts it.
- The scene (`RenderContext`) has a fixed size; the damage repaint of the spike uses a context of the region size (`reset_with` can resize an existing one). `render_with` has `offset` and takes a pixmap of another size, but it does not skip the work for a part of the scene.
- `Level::fallback()` exists only with the `force_support_fallback` cargo feature of fearless_simd (the spike enables it); the `Level` variants are public enums, so a level can be forced from the detected token (`Level::as_avx2()` and so on) without `unsafe`.
- Glyphs: vello_cpu has a glyph run API (`glifo`, `glyph_run`) with an experimental glyph atlas cache; the spike measured plain paths only, comparable to the paths zelazo's `outlines.rs` caches.
- Not measured: a Cortex-A9 or any other device, memory use, the `glyph_run` path, group opacity layers and blend modes other than Copy, a video-sized frame (the TS-9 case here is 640x400).

## In the framework (`just stable_benchmark 4e9d6151 --quick`, A-B-A, tiny-skia against vello_cpu, one machine)

| scenario | tiny-skia ms | vello_cpu ms | change | A noise |
|---|---|---|---|---|
| settings_hover | 0.02 | 0.04 | +135% | 2.8% |
| editor_typing | 0.25 | 0.25 | +3% | 3.4% |
| list_scroll | 0.31 | 0.53 | +72% | 9.6% |
| ui_spot_gpu | 2.54 | 2.99 | +18% | 7.7% |
| table_sort | 8.32 | 8.50 | +2% | 0.2% |
| video_tiles_cpu | 3.13 | 3.96 | +26% | 0.5% |

The GPU scenarios (`wheel_gpu`, `card_*_gpu`, `text_wall_gpu`, `mjpeg_1080p`) are within their noise of 16-30%. The CPU scenarios did not get faster in the framework, unlike the spike's scene: the framework's frames are mostly small damaged regions, which in vello_cpu cost a full-size context's strips, a copy of the region to a scratch pixmap and back (`EXTERNAL_DEPS.md` vello_cpu, vello_cpu), and a scrolled list no longer moves its pixels (`list_scroll`). A scaled video frame goes through vello's bilinear sampler instead of tiny-skia's (`video_tiles_cpu`). Worth a profile before deciding that the numbers of the spike hold for the framework; `TODO.md` lists the Cortex-A9 measurement.

## How to reproduce

From `spikes/vello_cpu_vs_tiny_skia/` (`just --list`): `just run` (times, differences, PNGs in `tmp/spikes/vello/`), `just run-scalar`, `just run-mt 4`, `just run-quality`, `just determinism`, `just accuracy`, `just workarounds`, `just aarch64` (needs cargo-zigbuild, qemu-user, `qemu-arm` and `/usr/arm-linux-gnueabihf`), `just size`, `just test`.
