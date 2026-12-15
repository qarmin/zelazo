# External dependencies

Bugs, gaps, inconveniences and pitfalls in external dependencies and tools, each with the place of its workaround in zelazo. An entry keeps its number when its status changes. Nothing is reported automatically: the maintainer reports (style: the `gh-issue-style` skill), and after reporting the status changes to `reported - <link>`.

Statuses: `to report`, `to confirm` (first a minimal example on a clean project and a check whether it is already reported or fixed in a newer version), `reported - <link>`, `fixed upstream` (the workaround goes when zelazo has moved to the release), `pitfall` (not a bug, behavior to know and work around; most are also in `WORKFLOW.md`).

An entry: project and version, what is wrong or missing, a minimal example or the place in the zelazo code with the workaround, status.

## To report

### tiny-skia 0.12.0

Report at: https://github.com/linebender/tiny-skia/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| TS-1 | A stroke 1 px wide or less goes through the hairline path without joins: the corners of a rectangle have about 77% coverage instead of 100%. Example: `stroke_path` of a 10x10 rectangle with `Stroke { width: 1.0 }` on whole pixels and reading the corner pixel. | `crates/zelazo-raster-cpu/src/shapes.rs` (the border as a ring: the outline minus the shrunk outline, filled with the even-odd rule) | to confirm |
| TS-2 | Without a mask `fill_path` picks the low precision pipeline (lowp), with a mask the high one: the same shape gives different pixels depending on whether there is a clip. For a renderer with damage regions (the same shape once with a mask, once without) this is a difference visible in frame comparison. There is no public way to choose the pipeline other than `Paint::force_hq_pipeline`. | `crates/zelazo-raster-cpu/src/clip.rs`, `renderer.rs` (`force_hq_pipeline = true` everywhere) | to report (a request to document it or make it consistent) |
| TS-3 | A clip mask from a rectangle whose one axis has a size of the order of ±8e37 (a clip "unbounded" in one axis) comes out empty instead of clipped to the surface. | the clip is clipped to the surface before building the mask (`crates/zelazo-raster-cpu/src/clip.rs`) | to confirm |
| TS-4 | `Pixmap::pixel(x, y)` checks only the index in the buffer, not `x < width`: an `x` beyond the width returns a pixel from the next row instead of `None`. | tests read pixels with their own function | to confirm |
| TS-5 | The f32 sums in the scanner are not exact when a path is shifted by whole pixels and the coordinates cross a power of two (a glyph at x 1019.99994): the coverage of a shifted glyph differs from the coverage computed in place (2238 out of 1.02 million cases). That is the nature of f32, but there is no API "path coverage as an A8 mask in local coordinates", which would allow computing it once. | `crates/zelazo-raster-cpu/src/coverage.rs` (`moves_exactly`) and the own glyph coverage cache | to report (a feature request) |
| TS-6 | `default-features = false` turns off `simd` without a warning, the pipelines then compute on a scalar `f32x8` (4x1080p video: 39 versus 117 fps). It is worth describing in the README that `simd` matters for performance. | `crates/zelazo-raster-cpu/Cargo.toml`, `crates/zelazo-gpu/Cargo.toml` | to report (documentation) |
| TS-7 | Filling a large rounded shape under a mask is computed by the high precision pipeline over the whole shape, also where the mask is zero. | own blending from the remembered coverage, skipping runs of 16 pixels (`crates/zelazo-raster-cpu/src/coverage.rs`) | to report (performance) |
| TS-9 | Drawing an opaque pixmap at its own size on whole pixels (`draw_pixmap` with an integer translation, or a `Pattern` with a translation) still runs the per-pixel sampling pipeline (`gather`, `transform`, `round`, `source_over`; highp under a mask): a 320x240 camera frame cost about 25 ms and a 906x1280 page about 1 s per frame on a Cortex-A9, where a row copy gives the same pixels. | `crates/zelazo-raster-cpu/src/media.rs` (`copy_whole_pixels`, `ScaledImages`) | to report (a request for a blit fast path) |
| TS-10 | `draw_pixmap` fills its quad with `anti_alias: false` (as Skia does), and `PixmapPaint` has no way to ask otherwise, so a pixmap drawn turned (`Transform::from_rotate_at`) has jagged edges, while `SpreadMode::Pad` repeats its edge pixels out to them. Example: `draw_pixmap` of an opaque 40x20 pixmap with `from_rotate_at(30.0, ..)` and `FilterQuality::Bilinear`; the pixels along the slanted edges are fully on or off. | a transparent pixel of padding around the turned layer's picture, which bilinear sampling blends the edges into (`crates/zelazo-raster-cpu/src/turned.rs`, `draw_turned`) | to report (a request: an `anti_alias` in `PixmapPaint`, or a note in the docs) |
| TS-11 | `Rect::round` (tiny-skia-path 0.11.4 and 0.12.0, `floating_point.rs`) computes `saturate_from(x.floor() + 0.5)`, and the conversion to `i32` truncates, so it is `floor(x)`, not Skia's `floor(x + 0.5)`; a non-antialiased `fill_rect` therefore leaves out a row or column whose pixel centre is inside the rectangle. Example: `fill_rect` of `Rect::from_xywh(4.0, 2.115, 24.0, 13.77)` with `anti_alias: false` paints rows 2-14, row 15 (centre 15.5 < 15.885) stays empty. | the rectangle is snapped to pixel centres before `fill_rect` (`crates/zelazo-raster-cpu/src/media.rs`, `fill_with`) | to report |
| TS-12 | `fill_rect` (the rectangle pipeline, `pipeline/blitter.rs`: `blit_rect_rp`) with `BlendMode::Source` and a clip mask scales the source by the mask (`MaskU8`) and stores it without loading the destination, so every pixel of the rectangle outside the mask becomes transparent black instead of staying as it was; with `SourceOver` the same mask works. Example: an 8x8 pixmap filled red, a mask of its left half, `fill_rect` of the whole pixmap with a blue opaque `Pattern` and `BlendMode::Source`: (1, 1) is blue, (6, 1) is (0, 0, 0, 0) instead of red. | `Source` (which skips blending for opaque pictures) only where no mask clips (`crates/zelazo-raster-cpu/src/media.rs`, `replacing`) | to report |

### vello_cpu 0.5.0 / fearless_simd 1.3.0 (the CPU rasterizer of zelazo, `docs/results/VELLO_CPU_SPIKE.md`)

Report at: https://github.com/linebender/vello/issues (vello_cpu, vello_common) and https://github.com/linebender/fearless_simd/issues (SIMD levels). The entries are what would make vello_cpu better than tiny-skia everywhere, weak 32-bit ARM devices included. Numbers come from the spike (`spikes/vello_cpu_vs_tiny_skia`, x86_64 Ryzen 9 7900, qemu for ARM).

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| VC-1 | The output is not byte-identical across SIMD levels: a 1 px even-odd ring of 60 rounded rectangles differs in exactly 1 pixel by 1 level between the scalar fallback, SSE2, SSE4.2 and armv7 (scalar) on one side and AVX2, AVX-512 and aarch64 NEON on the other; 19 other primitives are identical at every level. Example: `just determinism` in `spikes/vello_cpu_vs_tiny_skia` (`border_1px_ring`). The cause and the workaround are in the VC-1 notes below once found. | see the notes | to report |
| VC-2 | `fearless_simd` 1.3.0 has no SIMD level for 32-bit ARM, so on armv7 (Cortex-A9 with NEON) `Level::new()` is the scalar fallback: 1.6x to 2.8x slower than AVX-512 here (`rrect_fill` 0.304 against 0.146 ms, `glyphs_13px` 1.275 against 0.755 ms, `scene_full_frame` 1.909 against 1.089 ms); a NEON level for `armv7` (`target_feature = "neon"`, core::arch::arm) is what the weak devices need. | none | to report (fearless_simd) |
| VC-3 | Rounded rectangle fills (alpha 200 over white) differ from an analytic 16x16 point sampled reference by up to 36 levels in both the u8 and the f32 pipeline (tiny-skia: 23), although the mean error is lower (0.22 against 0.27 levels); the coverage of corner pixels could be exact. Example: `just accuracy`. | none | to report (to confirm first) |
| VC-4 | `RenderContext` has a fixed size and `render_with` takes an `offset` and a pixmap of another size but does not skip the work for the part of the scene outside the region, so a damage repaint of a small region needs a second context of the region size, the scene replayed with a translation (96x48 region: 0.038 ms). A `render_with` that clips the strips and the fine rasterization to a region of the pixmap would make damage repaints one context. | `crates/zelazo-raster-cpu` (a context per region size) | to report (feature request) |
| VC-5 | `Level::fallback()` exists only with the `force_support_fallback` cargo feature of fearless_simd, which is not reachable from vello_cpu's features; forcing the scalar level for a determinism test needs a direct dependency on fearless_simd with that feature. | `crates/zelazo-raster-cpu/Cargo.toml` | to report |
| VC-6 | A `Mask` of another size than the render context is ignored silently by `push_layer`, no panic, no message. | masks are built at the context size (`crates/zelazo-raster-cpu/src/clip.rs`) | to report |
| VC-7 | With the `multithreading` feature `flush()` is required before `render` and a missing one panics; filter layers (`push_filter_layer`) panic with multithreading; a single worker is a loss (`rrect_fill` 0.181 ms against 0.146 ms without the feature), while 4 workers win on big scenes (`scene_full_frame` 0.422 against 1.091 ms) and lose on small ones (`scene_damage_96x48` 0.054 against 0.038 ms). Falling back to the single thread path below a size threshold and an error instead of a panic would help. | multithreading is not used | to report |
| VC-8 | Images and `Pixmap` are limited to `u16` sizes (65535) and `from_peniko_image_data` asserts it (a panic, not an error). | the size is checked before building an image (`crates/zelazo-raster-cpu`) | to report |
| VC-9 | There is no A8 path coverage API: no way to get "the coverage of this path in local coordinates as a mask" (masks are built from pixmaps), so a glyph coverage cache that blends remembered coverage (TS-5 and TS-7 of tiny-skia, the 16 pixel runs skipped under a mask) cannot be written on top of vello_cpu. A rounded rectangle under an alpha mask costs 0.424 ms against 0.157 ms through a clip path. | own coverage cache in `crates/zelazo-raster-cpu` | to report (feature request) |
| VC-10 | The glyph run API (`glifo`, `glyph_run`) with its glyph cache is experimental; paths of glyph outlines drawn one by one (what zelazo does) cost 0.759 ms for 22 lines of 13 px text. A stable cached glyph path with subpixel positions would let applications drop their own outline caches. | own outline cache (`crates/zelazo-raster-cpu/src/outlines.rs`) | to report (stabilize) |
| VC-11 | A clean build is slow and the binary big: a one-circle program builds in 66 s on one core (12 s on 24 threads) against 8 s (2.1 s) for tiny-skia, 21 s with `default-features = false, features = ["std", "u8_pipeline"]`; the stripped binary is +0.67 MB (+0.62 MB without `text` and `png`) over tiny-skia alone. The `text` and `png` features are on by default although a renderer that draws its own paths needs neither. | `default-features = false` in `crates/zelazo-raster-cpu/Cargo.toml` | to report (default features, build time) |
| VC-12 | The f32 pipeline (`RenderMode::OptimizeQuality`) is 3-4x slower than the u8 pipeline (`rrect_fill` 0.596 against 0.146 ms) with a mean error that is the same (0.220 against 0.224 levels, VC-3) and max error 36 in both. | the u8 pipeline is used | to report (documentation, or make the f32 path faster) |

### taffy 0.16.1 (found on 0.15.1, still there in 0.16.1: the tree API is the same as in 0.16.0)

Report at: https://github.com/DioxusLabs/taffy/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| TA-1 | `TaffyTree` does not say which boxes changed in the last `compute_layout`: after a partial recomputation one has to ask `layout()` of every node (with 20,000 nodes that is most of the time of a frame in which one text changed). A list "written in this pass" or a pass number on the node is missing. | own tree for the taffy algorithms (`crates/zelazo-layout/src/tree.rs`: `written`, `stamps`), without `TaffyTree` and the slotmap; `ui_spot_memo_5000` 646 -> 908 fps | to report (a feature request) |
| TA-2 | `TaffyTree` keeps the children list per node in a slotmap and has no cheap insertion or removal of a run of nodes that keeps the neighbors' cache (menu, dialog, row). | `Remembered::splice` in the own tree (`crates/zelazo-layout/src/remember.rs`) | to report (a feature request, together with TA-1) |
| TA-3 | The algorithms descend the tree recursively: a deep tree overflows the stack. | IR depth limit 48 (`crates/zelazo-ir/src/validate.rs`) | to confirm (whether it is reported) |
| TA-5 | The cache of a node is keyed on both sides of the available space, also for a leaf whose measure function reads only the width: a text in a button in a wrapping row is asked 10 times a frame for 3 different answers (the available height is `20`, `MinContent` or the height of the row). A way for a leaf to say which inputs its size depends on would make the other 7 cache hits. | none; the measuring itself is cached per text (`crates/zelazo-text/src/engine.rs`), and a text that takes the room it took does not reach taffy at all (`crates/zelazo-layout/src/answers.rs`) | to confirm (whether it is by design) |

### parley 0.14.0 / fontique 0.14.0

Report at: https://github.com/linebender/parley/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| PA-3 | `default-features = false` in fontique turns off fontconfig without a replacement; `fontconfig-dlopen` has to be enabled explicitly through a direct dependency, because parley does not forward this feature. | `crates/zelazo-text/Cargo.toml`, `crates/zelazo-text/src/engine.rs` | to report (a forwarding feature in parley) |
| PA-4 | Text laid out for painting at a rounded width different from the one it was measured at wraps into an extra line; there is no cheap way to ask "how many lines at width W" without a full `break_all_lines`. | text clipped to the extent of the command in both renderers (`docs/DECISIONS.md` question 41) | to confirm |
| PA-7 | A positioned glyph does not say which bytes of the text it comes from: `Glyph` has no cluster index, and `GlyphRun` keeps its range of clusters private (`shaped_clusters`), so coloring the glyphs of a byte range without making a styled span (a brush) per range, which means a new layout per selection, needs the glyphs of `Run::visual_clusters` zipped with `positioned_glyphs` in the hope that both give them in the same order. | `cluster_starts` in `crates/zelazo-text/src/shaped.rs` (falls back to the run's first byte when the counts differ) | to report (a feature request: the text range or cluster index of a positioned glyph) |
| PA-8 | No cheap path for a short label of one style: `RangedBuilder::build` of a 7-character ASCII text is about 29 thousand instructions (callgrind, `ui_full_1000`: shaping 19, analysis with bidi and line segmenting 6, font selection 5), and walking the clusters of a run to learn which bytes each glyph comes from (`Run::visual_clusters`, `Cluster::glyphs`, see PA-7) another 6 thousand per collected layout. A page whose every text changes pays it per text and frame. | each text is built once per frame and shaped whole once (`TextEngine::built`, `whole`) | to confirm (a minimal benchmark on a clean project) |
| PA-9 | No way to lay text out with glyph advances rounded to whole pixels, as Chrome on Linux (no subpixel positioning) and toolkits on hinted FreeType advances do: `quantize` of `ranged_builder` rounds only vertical metrics. A design matched against Chrome screenshots ends words up to 3 px away ("Playlist" in Roboto 500 at 14 px: 44 px instead of 47 px). It cannot be added on top: the advances are not writable before line breaking, alignment and content widths use them, and a per-cluster `LetterSpacing` correction splits the shaping items at every style change (`shape/mod.rs` itemizes on letter spacing), which drops kerning between clusters. | `crates/zelazo-text/src/pixel.rs` (`TextAdvances::Pixel`): the glyphs of parley's lines are placed again on rounded advances (own advance from skrifa's `GlyphMetrics`), wrapped text is broken over the pieces `break_all_lines(Some(0.0))` gives and the breaks handed back with `break_next_with_length`; content widths and carets are computed from the same advances, not from parley's | to report (a request: a builder option, or letter spacing that does not itemize; the workaround reshapes nothing but walks every line again) |

### resvg 0.51.0

Report at: https://github.com/linebender/resvg/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| RS-1 | `default-features = false` turns off text without a runtime warning: a `<text>` element in a file simply disappears from the drawing. A log or an error "the file contains text, and the `text` feature is off" would help. | `crates/zelazo-svg` (icons are paths; described in the crate documentation) | to report (minor) |

### wgpu 31.0.1

Report at: https://github.com/gfx-rs/wgpu/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| WG-3 | Creating devices on several threads at once sometimes crashes in the Vulkan loader with the validation layer (lavapipe, 1 in 40 runs under load; backtrace: `create_bind_group_layout` in `wgpu_core::Device::new` in `libVkLayer_khronos_validation`). It is not known whether wgpu, the layer or lavapipe is to blame. | one shared device in tests (`Gpu::shared_headless`, `crates/zelazo-gpu/src/context.rs`) | to confirm (minimal example: N threads, each `request_device` + `create_bind_group_layout`) |
| WG-5 | On Wayland the GL backend creates the EGL window surface with `EGL_RENDER_BUFFER = EGL_SINGLE_BUFFER` (all of Linux except ANGLE on X11, `wgpu-hal` `gles/egl.rs`). Vivante's EGL (i.MX6 GC2000+, NXP hardknott, weston g2d) honours it: `eglSwapBuffers` never attaches or commits a buffer (`WAYLAND_DEBUG`: `wl_surface.frame`, `wl_viv.create_buffer`, then nothing), the first present takes 2.6 s, the window never maps and the frame callback never comes, so the application shows one frame that is never seen. With `EGL_BACK_BUFFER` (a local patch of that line) the window draws, text slightly softer than on the CPU path. | `Renderer::Auto` leaves a Vivante GL adapter (`Gpu::blank_window`, `crates/zelazo-shell/src/gfx.rs`) for the glow renderer, whose EGL surface (glutin) has a back buffer, and for the CPU renderer when glow cannot be used either | to report (Vivante EGL on Wayland, minimal example: a wgpu GL surface on any i.MX6/i.MX8 with weston) |
| WG-6 | Four 1080p I420 streams (12.4 MB of plane uploads through `Queue::write_texture` and four conversion passes a frame) reach 25 frames a second on the GL backend on Intel UHD (TGL GT1, Mesa 26.0.8) while the same uploads through `glTexSubImage2D` in zelazo's own glow renderer reach 51 on the same driver, and wgpu on Vulkan 48 (a benchmark run of 2026-11-16, scenario `video_4x1080p30`); the window thread's part is 4.5 ms, so the time is in the render thread. Not seen on llvmpipe (47 against 48 here). The cause is not found: a guess is the staging copy and the texture update of a texture the previous frame still uses. | on OpenGL the glow renderer draws (`ZELAZO_RENDERER=glow`) | to confirm (measure the upload alone on a real GPU) |

### winit 0.30.13

Report at: https://github.com/rust-windowing/winit/issues (WI-5: https://github.com/PolyMeilex/sctk-adwaita/issues)

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| WI-4 | On Wayland the first configure fits a new window into the bounds the compositor suggests (`configure.suggested_bounds`, the work area less the title bar) when it lets the client pick the size, so a non-resizable window taller than that comes out shorter than `with_inner_size` asked (1024x1280 became 1024x1245 on GNOME with client-side decorations) and nothing tells the application except the size in `Resized`; a `request_inner_size` after `create_window` is not fitted. | `crates/zelazo-shell/src/gfx.rs` `hold_size` (min/max size and the request again after creation, as eframe does) | to report |
| WI-5 | sctk-adwaita 0.10.1 (winit's `wayland-csd-adwaita`, on by default): winit makes the Adwaita frame for every window on a compositor without server-side decorations, also one built `with_decorations(false)` or fullscreen (it only hides it), and `AdwaitaFrame::new` then runs `gsettings get ... titlebar-font`, `fc-match sans-serif`, reads and parses the font, and `dbus-send --reply-timeout=100` for the button layout, all on the main thread before the first frame: about 75 ms of the first frame of a device application on the i.MX6 (weston 10), 180 ms under strace. The title text and button layout could be loaded when the frame is first shown. | `zelazo-shell` feature `wayland-csd` (on by default) turns winit's `wayland-csd-adwaita` on; a device build leaves it out | to report |
| WI-6 | sctk-adwaita 0.10.1 on GNOME Wayland: every start logs `WARN sctk_adwaita::buttons: Ignoring unknown button type:` with an empty type, from an empty or unusual `button-layout` in the GNOME settings; harmless noise in the log. | none (`wayland-csd` feature) | to report at sctk-adwaita |
| WI-7 | winit 0.30.13 on Wayland: when no compositor socket is found the error is only `os error at .../wayland/event_loop/mod.rs:89: Could not find wayland compositor`, without saying that `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` are where it looked; a process that changed `XDG_RUNTIME_DIR` (a mock mode) cannot open a window and the message does not say why. Reproduced with `weston --backend=headless --socket=wl-test`. | none | to report |

### iced 0.14.0 (iced_wgpu 0.14.0)

Report at: https://github.com/iced-rs/iced/issues

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| IC-1 | iced_wgpu uploads a raster image over 2 MiB (`MAX_SYNC_SIZE` in `image/cache.rs`) on a worker thread and draws nothing until the upload comes back; a video shown as a new `image::Handle::from_rgba` per frame (1080p, 8 MiB) never appears, because by then the handle has been replaced and the finished upload is trimmed, and the worker queue falls behind. tiny-skia shows the same handles. Example: four 1920x1080 RGBA handles replaced at 30 fps under lavapipe or llvmpipe GL. | `spikes/iced/src/app.rs` (`video_path`: the wgpu backend draws through a `shader` widget with a persistent texture) | to confirm |
| IC-2 | The stock `text_editor` with 5 MB of text (75k lines): `Content::with_text` takes about 12 s and the first frame comes about 24 s after the start (release build, tiny-skia and wgpu alike). | `spikes/iced/src/editor.rs` (own virtualized editor, the default in the spike; `SPIKE_ICED_EDITOR=stock` for the stock one) | to report (performance) |

### rune (found at git 40504db3, the spike is now at fca5ad7)

Report at: https://github.com/anomalyco/rune/issues (the README says it takes no pull requests; issues are open)

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| RU-1 | The stock multi-line `text_input` (`TextEdit`) with 5 MB of text (about 100k lines): the first frame takes about 1.1 s, every frame after an edit takes over 1 s and one frame during typing took 22 to 24 s (release build, lavapipe); under a loaded machine the window stays black for the first seconds. | `spikes/rune/src/editor.rs` (own virtualized editor on `El::virtual_rows`, the default in the spike; `SPIKE_RUNE_EDITOR=stock` for the stock one) | to confirm (the `dev` branch re-lays only the paragraphs an edit touched since 2026-11-13, `changelog/unreleased/2026-11-13-edit-cost.md`; remeasure on a newer revision before reporting) |

### Tools and environment

| # | What | Where in zelazo (workaround) | Status | Report at |
|---|---|---|---|---|
| EN-5 | Vivante EGL 6.4.11.p4 (i.MX6 GC2000+, NXP wrynose, weston 10 g2d): `eglSwapBuffersWithDamage` damages the whole surface (`WAYLAND_DEBUG`: every `wl_surface.commit` of a GL client follows a damage of 1024x1280, for a spinner of 2.5 kpx), unless the client runs with `GPU_VIV_EXT_RESOLVE=0`; then the damage passed reaches the compositor (2.7 kpx a frame). A Qt application on the device starts with that variable. | none: the variable is set by whoever starts the application | to confirm (whether the variable has a cost elsewhere; NXP forum) | NXP community forum (i.MX graphics) |
| EN-6 | weston 10 g2d-renderer (i.MX, fbdev backend, `use-g2d=1`): a `wl_shm` buffer is copied whole on every commit, whatever its damage: the CPU renderer through softbuffer at 20 frames a second with 2.5 kpx changed costs weston 68% of a Cortex-A9 core, while a GL buffer (`wl_viv`) of the same frames costs it 3%. | `Renderer::CpuGl` (`ZELAZO_RENDERER=cpu-gl`): the reference frame uploaded to an OpenGL texture (only the changed regions) and shown through EGL, `crates/zelazo-shell/src/gfx.rs` | to confirm (weston of NXP, `libweston/renderer-g2d`) | NXP community forum / NXP weston-imx |
| EN-8 | Vivante GC2000+ (i.MX6, driver 6.4.11.p4, OpenGL ES 3.0 context): writing into an R8 texture (glTexSubImage2D with RED) is several times slower than into a LUMINANCE texture of the same size: the first glyphs of a list (a few row writes into a 2048x2048 atlas) took 18-28 ms with R8 and 4-5 ms with LUMINANCE. | `GlLevel::gray` in `crates/zelazo-gpu/src/gl/mod.rs` uses LUMINANCE on OpenGL ES 3.0 as on 2.0 | to confirm (NXP forum) | NXP community forum (i.MX graphics) |
| EN-9 | Vivante EGL (i.MX6, 6.4.11.p4, Wayland): once the thread that initialized an EGL display has ended, eglGetPlatformDisplay for that wl_display on another thread (not the main one) mostly returns EGL_NO_DISPLAY (glutin: "provided display handle is not supported"): 5 of 6 starts failed when the render thread made the context after the warm-up thread had ended, none while it stayed. | `crates/zelazo-gpu/src/gl/context.rs` `warm_up`: the warm-up thread parks for the life of the process | to confirm (minimal C example: init on a thread, join it, eglGetPlatformDisplay on a second thread) | NXP community forum (i.MX graphics) |
| EN-10 | cargo-zigbuild (zig 0.x as the linker, armv7-unknown-linux-gnueabihf.2.28): the binary's `memset` and `memcpy` resolve to zig's compiler_rt (`compiler_rt.memset`, `compiler_rt.memcpy.memcpyFast` in perf) instead of glibc's NEON versions. Measured on the i.MX6 (Cortex-A9, a Rust program filling 256 MB in chunks, glibc's taken through `dlsym`): memset 615 ms against glibc's 505 ms, memcpy about equal (620 against 600 ms). | none (both GUI ports are built this way; on the CPU renderer path memset is a few percent of a frame) | to confirm (whether newer zig links libc's versions first) | https://github.com/rust-cross/cargo-zigbuild/issues or https://github.com/ziglang/zig/issues |
| EN-12 | Mesa 26.0.8 llvmpipe (EGL, OpenGL ES 2.0 / 3.x and OpenGL 4.5 core): the first `GL_TIME_ELAPSED` query of a fresh context, begun before anything was drawn, answers with the clock itself (about 1.2e14 ns, the time since boot) instead of the time elapsed; every later query is right. Example: `GlHeadless`, `glBeginQuery(GL_TIME_ELAPSED)`, one draw, `glEndQuery`, `glFinish`, read `GL_QUERY_RESULT`. | the first query of a context is not used (`crates/zelazo-gpu/src/gl/timer.rs`, `GlTimer::end`) | to confirm (on a newer Mesa) | https://gitlab.freedesktop.org/mesa/mesa/-/issues |
| EN-13 | glutin 0.32.3 with Mesa 26.0.8 on Xvfb (no DRI3, llvmpipe): `eglQueryDisplayAttribEXT(EGL_DEVICE_EXT)` succeeds with `EGL_NO_DEVICE_EXT`, and `Display::device` (`api/egl/display.rs:221`) `debug_assert_ne!`s that it never does, so a debug build panics on the render thread; a release build goes on with a null device. Either Mesa breaks the extension's promise or glutin should return an error instead of asserting. | `crates/zelazo-gpu/src/gl/context.rs` `render_node_of` queries the device itself and takes a null one as unknown | to confirm (minimal example: `Display::device()` on an X11 EGL display under `xvfb-run`) | https://github.com/rust-windowing/glutin/issues (or https://gitlab.freedesktop.org/mesa/mesa/-/issues) |
| EN-15 | Mesa 26.0.8 (iris, Tiger Lake, GNOME Wayland and XWayland, glvnd): once `eglGetPlatformDisplay` is called a second time for the same native display (it returns the same `EGLDisplay`), `eglQueryDisplayAttribEXT(EGL_DEVICE_EXT)` on that display answers `EGL_TRUE` with no device (EGL_SUCCESS), on Wayland and X11 alike, before or after the second `eglInitialize`; the first get-and-initialize answers the device and `/dev/dri/renderD128`. Reproduced with a minimal glutin 0.32.3 + winit 0.30.13 program: `Display::new` twice on the event loop's display handle, the query on the first gives the device, on the second (and on the first again) none. Glutin's `Display::device` then trips its `debug_assert_ne!(device, NO_DEVICE_EXT)` (see EN-13). | `crates/zelazo-gpu/src/gl/context.rs`: `warm_up` reads the render node right after it initializes the display and the window context takes it from there (`warmed_render_node`); a hardware context with neither takes the render node of the only GPU `eglQueryDevicesEXT` lists | to report (minimal program: two `glutin::api::egl::display::Display::new` of one winit display handle, then `eglQueryDisplayAttribEXT(EGL_DEVICE_EXT)`) | https://gitlab.freedesktop.org/mesa/mesa/-/issues |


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
| WG-2 | The GL backend requires GLES 3.0; a GPU with only GLES 2 has no path at all (the i.MX6 GC2000+ does have GLES 3). | CPU renderer through softbuffer, chosen automatically when no adapter can be used; the glow renderer (`crates/zelazo-gpu/src/gl`) draws on GLES 2.0 too | not a bug (a wgpu project decision; described in `docs/TODO.md`) |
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

### arboard 3.7.0

| # | What | Where in zelazo (workaround) | Status |
|---|---|---|---|
| AB-1 | `Set::file_list` offers only `text/uri-list` (X11 and Wayland); there is no way to add another MIME type next to it, so Nautilus (which pastes and cuts only from `x-special/gnome-copied-files`) does not see the files zelazo copies. Minimal example: `Clipboard::new()?.set().file_list(&[path])`, then paste in Nautilus. | `SystemPlatform::set_clipboard_files` in `crates/zelazo-shell/src/platform.rs` (none yet) | to report (arboard issues) |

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
