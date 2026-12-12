# Performance - to do

Larger pieces of performance work that are not in `docs/ROADMAP.md` yet (the items there come first), each with the measurement behind it. What is finished lives in `docs/FEATURES.md`, the benchmark numbers in `docs/performance_analysis.md` and `docs/differences_performance.md`. Delete an item here when it is done or dropped.

## A view built whole for a small change

`ui_spot_20000`, `card_spot_2000`, `cost_checkbox`/`slider`/`combo`/`switch`: the window thread builds and compares every node. `ViewCx::memo` removes it where the application says what stays; without it the cost per node is what is left to cut.

- Measured (callgrind in steady state, `cost_slider`, 1007 sliders of 4 nodes): 19.2 M instructions per frame before the key and children fixes, 64% of it the view, 24% `memcpy` of elements (a `Node` is 680 B, an `Element` about 800 B and it is moved about 9 times on its way into the tree), 15% `format!` of part keys, layout's `find_changes` 15%.
- Left: the other widgets still build their part keys with `format!` (table, tree, tabs, pickers, menus; `zelazo-widgets` has about 150 `format!` calls, most of them keys, and some hand the key on as `&str`, so it is not a mechanical change) instead of `NodeKey::joined` or `NodeKey::formatted`; an application's own keys likewise.
- Left: the copies of an `Element`. `#[inline]` on every by-value setter did not remove them (the moves stay in the inlined body), so only a smaller element or building in place does. A smaller `Node` (the grid `columns`/`rows`/`auto_rows` and `inset` in an `Option<Box<...>>`, rare `Style` fields in a `Box` or an `Arc` shared by widgets of one kind) is 2-3 h with an uncertain gain: `Element.node` in a `Box` cut instructions in `rebuild` by 10% but made `paint` worse in large trees (freed 680 B blocks before layout), so it was reverted.
- `card_spot_2000` against `card_spot_500`: instructions per frame grow linearly (33.7 -> 130 M) but the frame time grows x6.3 for x4 cards, an IPC drop of about 1.5x because the working set (16 thousand nodes, the tree of the previous frame, layout, scene) falls out of the cache. Only a smaller `Node` or not building unchanged subtrees helps; estimate 1-2 days.
- Rejected: dropping the old tree on a separate thread (slower: glibc `malloc` frees foreign blocks under the arena lock and fights with the window thread; what remains is a pool or fewer allocations per node), a children list starting at capacity 2.

## The editor and text areas

`TextEngine::wrapped_carets` (a text area) still does its own parley build for every new line, where `caret_offsets` takes the layout built last.

## Memory on a GPU

About 60 MiB above the CPU renderer at idle. `MemoryHints::MemoryUsage` is already used (it took graphics memory from 300 to 54 MiB on Tiger Lake). RSS is about 100 MiB with wgpu, 87 with glow, 27 on the CPU renderer, because the wgpu process maps every Vulkan driver the loader finds (lavapipe and its `libLLVM`, nouveau) besides Intel's; with only Intel's (`VK_DRIVER_FILES`) it is 50 MiB and the first frame of the gallery comes slightly sooner. Idea: once an instance finds a hardware adapter, make the window's instance with the software drivers left out (`VK_LOADER_DRIVERS_DISABLE`); weighed against changing the environment of the process and the fallback to lavapipe, not done.

## Scrolling on the CPU renderer

- Position-independent glyph coverage (always from the position rounded to 1/4 pixel) would give cache hits also at new positions, but it changes pixels: it needs a conscious refresh of the golden images, a decision for the maintainer.
- `tree_wheel` gained almost nothing from the coverage cache; its cost is elsewhere and was not measured.
- Rounded rectangles cannot share coverage across positions bit for bit (the path is built in absolute position); it would need building the path at (0, 0) with a shift and a `moves_exactly`-like condition, a small gain.

## Idle memory

The CPU renderer keeps two copies of the frame (the tiny-skia pixmap and the softbuffer buffer), about 3.8 MiB at 1200x700, reclaimable only by drawing straight into the window buffer (changing the rasterizer's format from RGBA to 0RGB, a bigger piece of work).

## Measuring

`valgrind --tool=callgrind` works in the container (perf does not): `ZELAZO_RENDERER=cpu xvfb-run -a valgrind --tool=callgrind target/rdebug/benchmarks --seconds 30 --only buttons_spot --csv` in the background, `callgrind_control -z` after about 14 s zeroes the counters so the dump has only the steady state, then `callgrind_annotate --inclusive=yes`. The `rdebug` profile keeps the symbols.
