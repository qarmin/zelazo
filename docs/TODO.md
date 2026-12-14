# TODO

Loose list of what is still to do, grouped by area, in no particular order. Each item says what is missing. A finished item is deleted in the same commit (what is done is shown in `COMPARISONS.md`); decisions waiting for the maintainer are in `DECISIONS.md` ("Open decisions"), measurements in `results/performance_analysis.md`.

## Before publishing to crates.io

- Decide the final name, check that the crate names `zelazo-*` are free, and add `repository`, `description`, `readme`, `keywords` and `categories` to every `Cargo.toml`.
- Fill in `CHANGELOG.md` (only the 0.1 stub exists); breaking changes are allowed from 0.2 but must be described there.
- Report the entries of `EXTERNAL_DEPS.md` upstream (nothing is reported yet) and link the issues.
- Review the default features of `zelazo-raster-cpu` (`jpeg`, `tiff`): decision 61 leaves codecs to applications (`docs/DECISIONS.md` 23).
- Run the long checks once on the release commit: `just check`, `just cross`, `just test-aarch64`, `just test-window`, `just test-mutter`, `just doc`.
- `spikes/` keeps only code and `REPORT.md` tables in git; consider moving it to a separate repository later.

## Framework

- Animations sampled on the render thread (colors, transforms and spinning lines are sampled on the window thread on the application clock, without building the view). What blocks it: `Animator::apply` runs inside `Harness::render_frame` (`crates/zelazo-test/src/render.rs`) on the list the scene memory built, and that sampled list is what everything after it reads: the diff and damage (`take_damage`, which a window uploads), the CPU raster in `Incremental` and `Checked`, the glyph and asset checks, `rendered.list` behind screenshots and `display_list`, and the frame counters. Sampling on the render thread needs the painter to own an animator, receive the list before sampling with `Scene::motions`, and diff its own sampled lists for damage, while the harness keeps sampling for screenshots and the CPU paths on the same clock: two animators that must give the same pixels, and a ghost (a part fading out) known to both. An animation frame on the window thread today is a layout and scene memory pass with nothing changed, the sampling and the diff.
- IME with a real input method (ibus or fcitx, CJK text); today only synthetic tests and typing with IME handling enabled.
- macOS; glow has no WGL or CGL context, so on Windows and macOS only wgpu and the CPU renderer draw.
- An edit of `zelazo-test` rebuilds `cargo test --no-run -p zelazo-test` in about 3-4 s (2026-11-25, this machine under a load of 9 to 18 on 12 cores; `cargo --timings`: the lib 0.7-1.6 s, then the `tests/all` binary 2.3-4.4 s, against 1.6-2.0 and 10.5-11.5 s before the harness core), still at or over the 3 s budget of `just build-times`. Since `Harness<A>` is a typed shell over the non-generic `HarnessCore`, `cargo llvm-lines` of `tests/all` fell from 5.35 M lines to 2.48 M, and to 2.30 M with the runtime's helpers that need no application type (the focused field, scroll requests, the lists of windows and timer holds) taken out of `impl Runtime<A>`; of what is left, about 40% are copies of `Runtime<A>` methods for its 139 test applications (`update_only`, `new`, `build_views`, `pump`, `apply_theme`, `sync_windows`, ..., most of them generic through the message type: effects, timers, the log, the handlers) and 6% `Element<A>`. What would: the same split for the runtime, a non-generic runtime core (the UI store, focus, timers, windows, theme, views as `Node`s) with only the application's `update`, `view`, its handlers and its tasks behind an object-safe trait.
- Video from GPU memory on the remaining paths (`BEST_PRACTICES.md` "Video from an external decoder" has what works): Windows D3D11/D3D12 shared handles, as `WgpuPlanes` an application makes through wgpu-hal's DX12 or another type a `GpuSurface::native` returns. A macOS `IOSurface` needs nothing more from zelazo: an application can make Metal textures of VideoToolbox's planes on the window's `WgpuDevice` and hand them over as `WgpuPlanes`; not yet run on a Mac. The frames have to be tested on real hardware decoders (VA-API, V4L2 on the i.MX6 and i.MX8), not only on llvmpipe: which drivers take the planes one by one and which only the whole frame (`ZELAZO_DMABUF=whole` compares the two), whether tiled modifiers of the VPUs import, and how many decoded surfaces stay held by the renderers at once. The wgpu DMA-BUF import (`crates/zelazo-gpu/src/scene/dmabuf.rs`) and the EGL one (planes and whole) take linear buffers on Intel Tiger Lake (ANV, iris): the tests make real DMA-BUFs with udmabuf (`tests/common/udmabuf.rs`, needs `/dev/udmabuf` readable) and every format is imported and equals the reference; a VA-API decoder's Y-tiled NV12 surfaces (iHD, `I915_FORMAT_MOD_Y_TILED`, 4K JPEG through an application's hardware decoder) are imported on wgpu and glow, 120 of 120 frames, window against reference max delta 21 and no visible pixel; still open there: compressed (CCS) modifiers and the VPUs of the i.MX6 and i.MX8; an RGBA DMA-BUF is still downloaded on wgpu.
- winit 0.31 (the beta is fine), once `accesskit_winit` supports it: its latest 0.34.3 needs winit 0.30, and two winit versions must not land in `Cargo.lock`.
- `two_windows` measures nothing when one window covers the other on Wayland.

## Needs of applications (found porting a file manager)

- Verify: the `file-portal` chooser (`crates/zelazo-app/src/dialog/portal.rs`) was written against the portal specification and compiled, but never ran against a real `xdg-desktop-portal` (its request path, the `Response` signal and the filter format are untested); a Wayland-only system without zenity and kdialog is where to try it.
- Verify: notifications (`notify-send`) and sounds (`canberra-gtk-play`, `paplay`, `pw-play` on the freedesktop theme) of `zelazo-shell` only run on Linux and were tested for the missing-program path; macOS and Windows stay silent.
- Verify: `App::on_close` runs on the close button of the main window only, not when the process is killed or the event loop is exited by another route (a crash, `Session` driven without a window).

- `Element::scope(prefix)`: descendants get the prefix, so two panels with the same list need no `t{n}-` in every key (the default chosen unattended is to keep `NodeKey::joined` and not build this; the design is `DECISIONS.md` 26).
- Outgoing file drag (dragging files out of the window into a file manager; `on_files` only receives), `x-special/gnome-copied-files` next to the file clipboard's `text/uri-list` (Nautilus pastes only that, and a cut).
- A bundled fallback for CJK and emoji (a Noto subset behind a cargo feature) for a machine that has no such system fonts: with the `system-fonts` feature of `zelazo-shell` the system's fonts are loaded when a frame lacks glyphs (`Harness::system_fonts_when_missing`), and `MissingGlyph` is reported when even they lack one.
- The minimum size of a `split_view` pane from its content (its min-content size) instead of a number: `limits` and `keep_second` take pixels. `ViewCx::content` knows only scrolling nodes and a clipped pane's children stretch to its width, so the layout would have to report the min-content size of a node for the view to read.
- A one-line `Element::text` in a container of fixed height warns, or clips by default, instead of wrapping into a taller box; the explorer reports it as `ContentOverflows` today, whose hint now names `Element::ellipsis()` (what the warning should become is `DECISIONS.md` 27).

## Performance

Numbers from the laptop run of 2026-11-19 (`results/PERFORMANCE_ANALYSIS.md`) and the i.MX6.

1. Whole-page text changes: short plain labels skip parley (`ui_full_1000` and `text_wall` gained 40-60% fps under Xvfb, see `results/PERFORMANCE_ANALYSIS.md`); still slow: `card_full_500` (the taffy layout of 500 cards; their changed titles, which a flex row measures at their min-content width, are broken into lines without parley since 2026-11-21), labels in other scripts and `TextAdvances::Pixel` themes, which still go through parley; a lighter `ShapedText` (`collect` walks parley's clusters for every glyph). Headless (`zelazo-bench`, 2026-11-27, this machine): `card_full_gpu` 7.4 ms and `text_wall_gpu` 6.5 ms a frame; in `text_wall` (2000 labels through the quick shaper) measuring and shaping are about 30% of the instructions, the layout's check whether a changed text answers as before 33% (it includes that measuring), the scene 24%, with no single function above 5% (malloc 5%, the shaped-text cache lookup 4%).
2. A frame built while the previous one is painting: today the next frame is built only after the report of the previous one, so with vsync a build of about 15 ms loses every other refresh. A first attempt gave nothing on lavapipe; to repeat on a real GPU with vsync and a scenario that changes state from a timer.
3. CPU while scrolling at 60 fps: `list_1m` 36% of a core against egui's 7% in the benchmark run of 2026-11-23, measured while the benchmark's driver asked the window for its frame counter every 0.5 ms (under Xvfb at `ZELAZO_MAX_FPS=60`, `cpu`: the driver 8.5% and the control thread 3.5% of a core, and the core of the window thread kept at 3.6 GHz). The driver now sends each wheel turn with `next_frame: true` and gets the answer after the frame: the driver and control threads fall to about 1.5%, but the window thread's core, idle between frames, runs at 1.9-2.0 GHz (`powersave`) and its paint median doubles (3.96 -> 8.3 ms), so the same work shows as about 54% of a core instead of 41% there. The next laptop run measures the wheel scenarios that way, as the other toolkits' scripts are; which thread holds the CPU there is still to be measured. Headless, the window thread's share of such a frame (`zelazo-bench --only wheel_gpu`, layout and display list of `wheel_million` turned 400 px a frame, no painting) is about 1.0 ms and 7.3 M instructions on this machine (2026-11-27): layout 65% (taffy's flexbox for the rows that come into view 38%, placing 20%), the scene 27%; so at 60 frames a second it is about 6% of a core. In the window (glow on llvmpipe under Xvfb, callgrind of the window thread) a frame is about 9.6 M instructions, nearly all of it the same frame building, and the driver's control requests about 0.3 M: the window's own loop adds little, so the rest of the 36% is spent after the display list (the render thread's instances, the driver, presenting), to be told apart on a machine with a display.
4. Video: `video_4x1080p60` 45-48 fps against egui's 60, wgpu `gl` only 25 (`EXTERNAL_DEPS.md` WG-6); 4K at 131-135% CPU and 750-790 MiB against egui's 70% and 470-500. Those laptop numbers include a copy of every frame (8 MB at 1080p, 33 MB at 4K) that the benchmark itself made and the spikes do not; since its streams share the ring (`VideoFrame::from_planes`), under Xvfb on llvmpipe 1080p went 141 -> 185 presented frames a second (paint median 3.1 -> 1.8 ms, 352 -> 263 MB), 4K on glow 60 -> 120 (807 -> 505 MB) and on wgpu 22 -> 28 (1123 -> 687 MB), and with the alpha check of RGBA uploads read in blocks 1080p reaches 232 on wgpu and 240 (every frame sent) on glow, 4K 82 on wgpu (paint median 22.3 -> 8.0 ms) and 120 on glow (5.9 -> 4.1 ms): to measure again on the laptop. wgpu stays behind glow at 4K there (`write_texture` stages every byte once more on the CPU). On the CPU renderer a YUV frame drawn shrunk by two or more now converts only its level (see `COMPARISONS.md`, video levels); a frame drawn at nearly its size still converts every pixel. A grid of cameras whose decoder scales to the tiles (`zelazo-bench --only video_tiles_cpu`, nine 480x270 I420 streams, 2026-11-28, callgrind): after the conversion got cheaper (tables once per matrix, about 36 instructions a pixel) and opaque pictures stopped blending, tiny-skia's floating-point bilinear sampling was 61% of the repaint. A stretched picture is now sampled by `crates/zelazo-raster-cpu/src/bilinear.rs`, the texels and weights of each column and row worked out once and the four taps summed in tiny-skia's arithmetic (the same pixels, tested): the repaint went 11.3 -> 8.6 ms and 1548 -> 1115 M instructions (the sampling 1026 -> 612 M, about 88 instructions a pixel). The YUV conversion of a whole frame then runs in vectorized float lanes (460 -> 259 M, repaint 913 M, 8.4 -> 7.6-7.9 ms); the sampling is two thirds of what is left. Its four saturating float-to-byte casts per pixel were a third of the sampling; one packed SSE2 conversion on x86_64 took the repaint 7.7-8.2 -> 5.3-5.8 ms (interleaved A/B), the sampling now about half and the conversion 40%. Not measured on the i.MX6, where tiny-skia's ARMv7 build rounds without SIMD (whether ties still round to even there decides whether the pixels stay the same).
5. Memory on large pages: `ui_spot_20000` 285 MiB against egui's 171, `card_spot_2000` 201 against 112 (the laptop run, before layout styles were shared). Left per node: an IR `Node` of 504 bytes with `LayoutStyle` and `Style` inline (two views live while the next is built; boxing the rarely set parts changes the public IR) and taffy's cache of 408 bytes. Heap of `ui_spot_20000` in a window (heaptrack, 2026-11-23, peak about 165 MB): the nodes themselves about 50 MB (40 000 nodes of 496 bytes, two to three views alive at the peak), the layout tree 36 MB (`Tree::with_capacity` and growth in `zelazo-layout`), the scene's `Seen` list 9 MB, `assemble` 9 MB, the commands 8 MB, `NodePath::child` 6 MB; boxing the rare node fields, the rare layout fields and a 16-byte `Token` would save about 20 MB together. Boxing what widgets set routinely does not pay: size limits and insets behind a pointer (Node 496 -> 440 bytes) lowered that peak by only about 1 MB and cost 2.6% more instructions (callgrind, `ui_spot_20000`, `card_spot_2000`, `ui_full_1000`, 30 frames each), almost all in malloc and free, since every view build allocates the box again; only fields that are truly rare (grid, effects) belong behind one.
6. i.MX6: a scrolled plain list (a list of 400 rows) looks at every node again in the scene each frame and paints the visible ones again (31% of a core at 34.5 fps by the wheel, 28% at 06d5a5c; the profile in `results/PERFORMANCE_ANALYSIS.md` section 4; the layout now only moves such nodes by the scroll): the scene could move the kept commands of a scrolled subtree instead. A finger drag of the same list costs more (37%): its flat profile adds `Style::clone`, text fingerprints and GPU instance building, so something is built again in every frame while the button is down. In the framework alone a drag is no dearer than the wheel: a headless list of 400 pressable rows with `drag_scrolls` does the same work in a drag frame as in a wheel frame (no view build, 801 nodes placed, no command kept), so what an application builds again comes from its own view (a row that reads the press, the pointer or the hover). Headless (`results/PERFORMANCE_ANALYSIS.md` section 4, 2026-11-26) such a frame went 2.45 -> 1.97 M instructions (one hash per painted command, nodes out of sight passed by unread, a cheaper hit list, the ink of a shaped text kept with it); painting the visible rows again is now about 30% of it (making and hashing the new commands most of that), and moving their kept commands costs as much as painting them (a command is cloned and hashed either way): what would save it is keeping the commands of a scrolling box's content in the content's coordinates and applying the scroll after the scene (the diff, the damage, both renderers and the hit list then read the offset). Fullscreen video on glow is bound by the GPU.
7. The allocator on the window thread: the last view is freed on `zelazo-discard` between view builds, but in a window `card_spot_2000` builds its view in 7.4 ms against 5.4 headless and runs at 65 fps against 71 before this layout got faster. mimalloc is an application's choice (`BEST_PRACTICES.md`, measured as `zelazo-mimalloc` in `just benchmark`); left: fewer heap blocks per node where cheap, which shortens the drop with any allocator. heaptrack of `zelazo-bench --only card_spot_gpu` (2026-11-28, 28 000 nodes): about 100 000 allocations a frame, of which about 37 000 are the benchmark view's own `format!` keys, labels and color tokens (an application can build keys with `NodeKey::joined` / `NodeKey::formatted` instead), 18 000 the children vectors (`Element::adopt`, grown 1, 2, 4 as `.child` calls come), and about 2 000 each the handlers' `Arc`s and the widgets' label strings; so in the framework itself only the children vectors are left, and a builder that knows its child count up front (`with_children` reserves) avoids their growth.

Larger pieces of performance work, each with the measurement behind it:

### A view built whole for a small change

`ui_spot_20000`, `card_spot_2000`, `cost_checkbox`/`slider`/`combo`/`switch`: the window thread builds and compares every node. `ViewCx::memo` removes it where the application says what stays; without it the cost per node is what is left to cut.

- Measured (callgrind in steady state, `cost_slider`, 1007 sliders of 4 nodes): 19.2 M instructions per frame before the key and children fixes, 64% of it the view, 24% `memcpy` of elements (a `Node` is 680 B, an `Element` about 800 B and it is moved about 9 times on its way into the tree), 15% `format!` of part keys, layout's `find_changes` 15%.
- Left: the other widgets still build their part keys with `format!` (table, tree, tabs, pickers, menus; `zelazo-widgets` has about 150 `format!` calls, most of them keys, and some hand the key on as `&str`, so it is not a mechanical change) instead of `NodeKey::joined` or `NodeKey::formatted`; an application's own keys likewise.
- Left: the copies of an `Element`. `#[inline]` on every by-value setter did not remove them (the moves stay in the inlined body), so only a smaller element or building in place does. A smaller `Node` (the grid `columns`/`rows`/`auto_rows` and `inset` in an `Option<Box<...>>`, rare `Style` fields in a `Box` or an `Arc` shared by widgets of one kind) is 2-3 h with an uncertain gain: `Element.node` in a `Box` cut instructions in `rebuild` by 10% but made `paint` worse in large trees (freed 680 B blocks before layout), so it was reverted.
- `card_spot_2000` against `card_spot_500`: instructions per frame grow linearly (33.7 -> 130 M) but the frame time grows x6.3 for x4 cards, an IPC drop of about 1.5x because the working set (16 thousand nodes, the tree of the previous frame, layout, scene) falls out of the cache. Only a smaller `Node` or not building unchanged subtrees helps; estimate 1-2 days.
- Rejected: dropping the old tree on a separate thread (slower: glibc `malloc` frees foreign blocks under the arena lock and fights with the window thread; what remains is a pool or fewer allocations per node), a children list starting at capacity 2.

### The editor and text areas

`TextEngine::wrapped_carets` (a text area) still does its own parley build for every new line, where `caret_offsets` takes the layout built last.

### Memory on a GPU

About 60 MiB above the CPU renderer at idle. `MemoryHints::MemoryUsage` is already used (it took graphics memory from 300 to 54 MiB on Tiger Lake). RSS is about 100 MiB with wgpu, 87 with glow, 27 on the CPU renderer, because the wgpu process maps every Vulkan driver the loader finds (lavapipe and its `libLLVM`, nouveau) besides Intel's; with only Intel's (`VK_DRIVER_FILES`) it is 50 MiB and the first frame of the gallery comes slightly sooner. Idea: once an instance finds a hardware adapter, make the window's instance with the software drivers left out (`VK_LOADER_DRIVERS_DISABLE`); weighed against changing the environment of the process and the fallback to lavapipe, not done.

### Scrolling on the CPU renderer

- Position-independent glyph coverage (always from the position rounded to 1/4 pixel) would give cache hits also at new positions, but it changes pixels: it needs a conscious refresh of the golden images, a decision for the maintainer.
- `tree_wheel` gained almost nothing from the coverage cache; its cost is elsewhere and was not measured.
- Rounded rectangles cannot share coverage across positions bit for bit (the path is built in absolute position); it would need building the path at (0, 0) with a shift and a `moves_exactly`-like condition, a small gain.

### Idle memory

The CPU renderer keeps two copies of the frame (the tiny-skia pixmap and the softbuffer buffer), about 3.8 MiB at 1200x700, reclaimable only by drawing straight into the window buffer (changing the rasterizer's format from RGBA to 0RGB, a bigger piece of work).

### Measuring

`valgrind --tool=callgrind` works in the container (perf does not): `ZELAZO_RENDERER=cpu xvfb-run -a valgrind --tool=callgrind target/rdebug/benchmarks --seconds 30 --only buttons_spot --csv` in the background, `callgrind_control -z` after about 14 s zeroes the counters so the dump has only the steady state, then `callgrind_annotate --inclusive=yes`. The `rdebug` profile keeps the symbols.

## Devices

- i.MX8 (GC7000L): not run yet (the test device is not usable); to check wgpu with the Vivante `libEGL` or Vulkan, and whether the full-screen copy of the persistent texture every frame (zelazo-gpu does not use wgpu 31 `present_with_damage` yet, `docs/EXTERNAL_DEPS.md` WG-1) costs more than drawing on a fill-bound GPU.
- Window modes (`fullscreen`, `borderless`, touch) not tried on Weston with a real touch screen (`docs/DECISIONS.md` 17).

## Look

The states pages of `examples/gallery` (`States`, `More states`) show look problems that wait for a decision of the theme's design: `DECISIONS.md` 22 (focus ring), 24 (width of a text field in a row), 25 (empty disabled field), and a pressed text area, dropdown and selected tab that look like rest in the dark and neon themes (`surface-pressed` is 2-3 levels from `surface` there). Also not decided: the focus ring of a checkbox, a switch and a slider is the square tight box of the whole row or track and cuts through the mark (a ring with the control's radius and some room would read better, but changes the sizes `controls_have_the_sizes_the_design_asks_for` pins).

## Housekeeping

- The `rust-setup` template still lists the lint `from_iter_instead_of_collect`, which clippy removed.

## Lints to fix gradually

These clippy lints are set to `allow` in `Cargo.toml` because they fire in code that predates the lint set. Fix the sites, then delete the line from the list (counts are from the time of adoption).

- `format_push_string`: 10 sites
- `many_single_char_names`: 10 sites
- `while_float`: 5 sites
- `doc_markdown`: 4 sites
- `tuple_array_conversions`: 3 sites
- `inline_always`: 3 sites
- `single_option_map`: 3 sites
- `derive_partial_eq_without_eq`: 3 sites
- `single_match_else`: 3 sites

## Python lints to fix gradually

These ruff rules are in the `ignore` list of `pyproject.toml` because they fire in code that predates the rule set. Fix the sites, then delete the line from the list (counts are from the time of adoption).

- `ANN001` (unannotated-parameter): 387 sites
- `ANN201` (missing-return-annotation-for-public-function): 176 sites
- `PTH118` (os-path-join): 117 sites
- `S603` (subprocess-without-shell-equals-true): 73 sites
- `PLR2004` (magic-value-comparison): 61 sites
- `PTH123` (builtin-open): 60 sites
- `S607` (start-process-with-partial-path): 52 sites
- `E501` (line-too-long): 35 sites
- `CPY001` (missing-copyright-notice): 35 sites
- `INP001` (implicit-namespace-package): 34 sites
- `ANN202` (missing-return-annotation-for-private-function): 33 sites
- `PTH110` (os-path-exists): 27 sites
- `PTH120` (os-path-dirname): 22 sites
- `PLW1510` (subprocess-run-without-check): 21 sites
- `SIM115` (open-file-without-context-manager): 20 sites
- `PTH100` (os-path-abspath): 17 sites
- `PTH103` (os-makedirs): 13 sites
- `B905` (zip-without-explicit-strict): 12 sites
- `TRY003` (raise-exception-with-message): 10 sites
- `EM102` (f-string-in-exception): 9 sites
- `C901` (complex-structure): 8 sites
- `PTH208` (os-listdir): 8 sites
- `E731` (lambda-assignment): 7 sites
- `PLR0913` (too-many-parameters): 7 sites
- `PLR0917` (too-many-positional-parameters): 7 sites
- `RUF005` (collection-literal-concatenation): 6 sites
- `B023` (function-uses-loop-variable): 6 sites
- `PTH107` (os-remove): 6 sites
- `PLR0915` (too-many-statements): 6 sites
- `FBT003` (boolean-positional-value-in-call): 5 sites
- `ANN204` (missing-return-annotation-for-special-method): 5 sites
- `ICN001` (unconventional-import-alias): 5 sites
- `PTH207` (glob): 4 sites
- `ISC004` (implicit-string-concatenation-in-collection-literal): 4 sites
- `PTH119` (os-path-basename): 4 sites
- `PTH112` (os-path-isdir): 4 sites
- `PLW2901` (redefined-for-or-with-target): 4 sites
- `PLR0912` (too-many-branches): 4 sites
- `ANN002` (unannotated-args): 4 sites
- `DTZ005` (call-datetime-now-without-tzinfo): 2 sites
- `PLW0603` (global-statement): 2 sites
- `ARG005` (unused-lambda-parameter): 2 sites
- `E741` (ambiguous-variable-name): 1 sites
- `E722` (bare-except): 1 sites
- `FBT002` (boolean-positional-parameter-default): 1 sites
- `DTZ011` (call-date-today): 1 sites
- `BLE001` (catch-exception-or-base-exception): 1 sites
- `S324` (hashlib-insecure-hash-function): 1 sites
- `SIM108` (if-else-assignment-to-same-variable): 1 sites
- `RET503` (implicit-return): 1 sites
- `PERF401` (manual-list-comprehension): 1 sites
- `EXE001` (non-executable-file-with-shebang): 1 sites
- `PTH204` (os-path-getmtime): 1 sites
- `PTH113` (os-path-isfile): 1 sites
- `S606` (start-process-with-no-shell): 1 sites
- `EM101` (string-literal-in-exception): 1 sites
- `SIM105` (suppressible-exception): 1 sites
- `S311` (suspicious-non-cryptographic-random-usage): 1 sites
- `S310` (suspicious-url-open-usage): 1 sites
- `PLR0911` (too-many-return-statements): 1 sites
- `TRY300` (try-consider-else): 1 sites
- `S110` (try-except-pass): 1 sites
- `PLC3002` (unnecessary-direct-lambda-call): 1 sites
- `ARG002` (unused-method-parameter): 1 sites
- `F841` (unused-variable): 1 sites

## Python type checking

- `uv run pyrefly check` reports 112 errors (count at adoption of pyrefly); fix them and keep it at zero.
