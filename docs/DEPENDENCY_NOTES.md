# Dependency notes

What was learned about external dependencies and tools that is not to be reported: pitfalls that are not bugs, findings already reported or fixed upstream whose workaround waits for a release, and notes from the comparison spikes. Things still to report are in `TO_REPORT.md`; an entry keeps its number when it moves here.

## Waiting for an upstream release or answer

Already reported or fixed upstream; the workaround goes when the fix is released and zelazo has moved to it.

### parley 0.14.0 / fontique 0.14.0

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| PA-5 | No text truncation with an ellipsis (`text-overflow: ellipsis`) and no line count limit: the layout wraps or does not wrap, and "one line that ends with an ellipsis at width W" has to be assembled by hand from cluster positions and a second shaping of the shortened text. | `TextEngine::elide`, `elide_lines` (`crates/zelazo-text/src/engine_elide.rs`) and `shape_placed` (`crates/zelazo-text/src/engine.rs`) | already requested upstream - https://github.com/linebender/parley/issues/304 (open, not in 0.14.0; last looked at on 2026-11-25) |

### wgpu 31.0.1

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| WG-1 | No presentation with damage regions (`eglSwapBuffersWithDamageKHR`, `VK_KHR_incremental_present`): the whole frame always goes to the surface, so a window with one changed rectangle does a full-screen copy. On weak GPUs (Vivante) this is the main frame cost. | a persistent frame texture with repainted regions and a `copy_to` of the whole (`crates/zelazo-gpu`, `FramePresenter`); the glow path copies only the regions a window buffer misses (`EGL_EXT_buffer_age`) and swaps with damage (`crates/zelazo-shell/src/glow.rs`) | fixed in wgpu 31 (https://github.com/gfx-rs/wgpu/pull/10152: `Queue::present_with_damage`, Vulkan `VK_KHR_incremental_present` and EGL `eglSwapBuffersWithDamage`); zelazo-gpu does not use it yet, so the workaround stays until the presenter is moved to it |

## Pitfalls (not bugs)

Behavior to know and work around; most are also described in `docs/WORKFLOW.md`.

### tiny-skia 0.12.0

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| TS-8 | A stroke 1 px wide or less is a hairline whose antialiasing (as in Skia) spreads one unit of coverage per step along the line's major axis, so its ink per unit of length is `cos` of the angle to that axis: a 1 px line at 45 degrees leaves 0.71 of the ink of a vertical one and looks lighter (measured: a 45 degree line sums to 1.00 per row instead of 1.41). Example: `stroke_path` of a line from (10, 10) to (60, 60) with `Stroke { width: 1.0 }`, sum the alpha of one row. | lines are not stroked by tiny-skia: both renderers draw the capsules of `zelazo_scene::stroke` with egui's feathering (`crates/zelazo-raster-cpu/src/lines.rs`) | not a bug (Skia's hairline model; a pitfall in `docs/WORKFLOW.md`) |
| TS-13 | Nearest sampling (`FilterQuality::Nearest`) of a scaled pixmap maps a pixel centre through the inverted transform in f32, so a centre lying exactly on the edge between two texels lands on either one by rounding: over 9506 such centres (3-33 texels drawn at widths in quarter pixels from 0.25 to 99.75) 8599 took the later texel and 907 the earlier. Such centres are common (16 texels over 37 pixels, any image at 150%), and GPU samplers round them their own way. Example: a 16x12 image drawn at (150, 20) 51x37, pixel row 38 is 6 texels in exactly. | the CPU picks the texels itself in f64 and the GPU shaders exactly (`crates/zelazo-raster-cpu/src/nearest.rs`, `nearest_texel` in `crates/zelazo-gpu/src/scene/shader.wgsl` and `gl/scene.frag`): the later texel on an edge | not a bug (f32 transform), a pitfall |

### taffy

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| TA-4 | API changes between versions without a migration guide: `AlignItems` as a struct with constants (`FLEX_START`), `min_size` on `LengthPercentageAuto`, measuring leaves through `compute_leaf_layout`. | `crates/zelazo-layout/src/engine.rs` | not a bug (a pitfall in `docs/WORKFLOW.md`) |

### parley 0.14.0 / fontique 0.14.0

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| PA-1 | The file `NotoSans-SemiBold.ttf` registered through `Collection::register_fonts` becomes a separate family "Noto Sans SemiBold" (the name from the `name` table id 1 instead of the typographic id 16/17), so weight 600 of the "Noto Sans" family takes Regular. | `crates/zelazo-text/src/fonts.rs` (family and weight given explicitly at registration) | not a bug (2026-11-25: the file has only name id 1 "Noto Sans SemiBold" and no id 16/17; fontique 0.13 `register_fonts` takes id 16 first when present, so the explicit family stays for this file) |
| PA-2 | `Blob` has a global identifier counter: the same font bytes loaded twice are two different fonts for the caches (shaping, glyph atlas). | embedded fonts shared through `LazyLock` (`crates/zelazo-text/src/fonts.rs`) | not a bug (a pitfall) |
| PA-6 | `Layout::align` aligns lines within the container width, but there is no vertical block alignment and no rounding of the offset to whole pixels; an offset by a fraction of a pixel blurs glyphs hinted to the grid. | shifting glyphs by whole pixels after shaping (`shape_placed`), without `Layout::align` | not a bug (a pitfall) |

### wgpu 31.0.1

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| WG-2 | The GL backend requires GLES 3.0; a GPU with only GLES 2 has no path at all (the i.MX6 GC2000+ does have GLES 3). | CPU renderer through softbuffer, chosen automatically when no adapter can be used; the glow renderer (`crates/zelazo-gpu/src/gl`) draws on GLES 2.0 too | not a bug (a wgpu project decision; described in `docs/ROADMAP.md`) |
| WG-4 | An sRGB surface linearizes on blending and this cannot be turned off per pipeline; an application with already encoded colors must choose a non-sRGB format, and when the platform does not offer one, there is no way out. | choosing a non-sRGB format, falling back to a CPU frame if there is none (`crates/zelazo-shell/src/gfx.rs`) | not a bug (a pitfall; `view_formats` helps only partially) |

### winit 0.30.13

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| WI-1 | When `WAYLAND_DISPLAY` is in the environment, winit picks Wayland even with the `DISPLAY` of a private X server set; there is no "force X11" variable other than removing `WAYLAND_DISPLAY` (or the `with_x11()` API in code). | `tools/test_window_xvfb.sh` removes `WAYLAND_DISPLAY` | not a bug (a pitfall) |
| WI-3 | `Fullscreen::Borderless(None)` on X11 without a window manager does nothing and reports no error (the request goes to the root as `_NET_WM_STATE`, which nobody handles): the window stays at the size it asked for. On a device with a single program and no WM one has to set the screen size oneself. | `tools/window_mode_e2e.py` checks only that the window opens | not a bug (X behavior; to describe in the winit documentation) |
| WI-2 | On X11 without a window manager the window does not get keyboard focus by itself. | `xdotool windowfocus` in window tests | not a bug (X behavior) |

### cargo-zigbuild

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| ZB-1 | Version 0.20 did not link aarch64 tests (`--fix-cortex-a53-843419` unknown to the zig linker); 0.24 works. | `just doctor` requires the current version | fixed in 0.24 |

### serde_json

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| SJ-1 | A nesting limit of 128 levels on deserialization (every IR node is several JSON levels). Can be disabled only with the `unbounded_depth` feature and a manual `disable_recursion_limit`. | IR depth limit 48 | not a bug (a pitfall) |

### rune (spike)

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| RU-2 | `rune_kit::Select::width` applies only to `SelectAppearance::Field`; the default `Inline` appearance ignores it and with no `current` value and an empty placeholder the closed select draws only its chevron. | `spikes/rune/src/ui_scene.rs` (`UiKind::Combo` uses `Field` with `current`) | not a bug (the `dev` branch documents `Select::width` as ignored for `SelectAppearance::Inline`, 2026-11-25) |

### Tools and environment

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| EN-2 | cargo: a `path` dependency on a crate from another workspace that has a git dependency from a private server requires access to that server at the first resolution of `Cargo.lock`, even when the revision is already in `~/.cargo/git`; `--offline` does not help without a lockfile. | in the ported application the lockfile started from a copy of that workspace's lockfile | not a bug (a pitfall; possibly a request for "take the revision from the local git database when the network does not respond") |
| EN-3 | WGSL (naga in wgpu 31): `from` is a reserved word, so `var from` is a parse error only at runtime (when creating the shader module), not when compiling the crate. GPU tests catch it right away; without them the error would show up in the window. | variable names in `crates/zelazo-gpu/src/scene/shader.wgsl`; shader validation in `build.rs` through `naga` to be considered | not a bug |
| EN-4 | GLSL: `packed` (like `half`, `input`, `output`, `sample`, `filter`, and `flat` in GLSL ES 1.00) is a reserved word, so a variable of that name is refused only when the driver compiles the shader, not when the crate compiles. The GL tests catch it right away. | variable names in `crates/zelazo-gpu/src/gl/*.frag` | not a bug |
| EN-7 | Vivante GC2000+ (i.MX6, driver 6.4.11.p4): a fragment shader with a branch per kind of quad costs every fragment the work of all branches, and five interpolated `vec4` (GLSL ES 1.00 has no `flat`) cost a third of the frame rate on their own: a list scrolled at 5 frames a second with the one program for every quad, 20 with a shader that only reads the five inputs, 32 with one that reads the color. Building that program took 1.3 s. | `crates/zelazo-gpu/src/gl/kinds.rs`: a program per class of quads, a fast one with two inputs for boxes and glyphs on whole pixels, the rare classes built when first needed | not a bug (a weak GPU; the way to draw for it) |
| EN-14 | Mesa 26.0.8 (llvmpipe, EGL, OpenGL ES): a context of OpenGL ES 2.0 asked for is an OpenGL ES 3.2 one, so it has pixel unpack buffers and vertex array objects; and a YUV DMA-BUF imported whole (`NV12`, `YU12`, `NV16`, `YU16` sampled through `samplerExternalOES`) of an odd width or height reads chroma at other places than planes of `ceil(side / 2)` (zelazo's own conversion and DRM's plane sizes), so such frames differ there by up to 255 while even sizes stay within 2 levels. | `GlPlanes` restores state by the context's version, not the renderer's level (`crates/zelazo-gpu/src/gl/native.rs`); the whole-frame import is only the fallback after planes (`DmaBufImporter::import_any`), tested at even sizes (`tests/gl/dmabuf.rs`) | not a bug (an ES 3 context serves ES 2 programs; DRM leaves odd chroma sizes to the driver) |
| EN-1 | `perf` does not work on some laptops or in the container (kernel permissions); profiling only through callgrind and samply. | `docs/WORKFLOW.md` | not a bug |
