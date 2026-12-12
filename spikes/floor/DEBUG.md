# DEBUG.md - damage-tracking and overlay prototype

Prototype of the debug facilities wanted from the UI core, implemented in `floor-cpu --scenario idle` (about 400 lines: `src/scene.rs`, `src/overlay.rs`, `src/present.rs`, the idle half of `src/bin/floor-cpu.rs`). It is not a toolkit, only proof that these facilities are cheap when the core owns the frame loop.

## What it is

- Retained scene: `Vec<Node>` in z-order (name, rect, colour, radius, visible), 26 nodes (sidebar, panels, buttons, slider, progress bar, a floating dialog that overlaps three panels, a tooltip).
- Every mutation (`set_color`, `move_to`, `resize_w`, `set_visible`, hover) pushes the old and new rect into a damage list. Nothing else may request a repaint. No damage means no frame, no wakeup (ControlFlow::WaitUntil the next scripted event or the end).
- At frame time the damage list is coalesced (intersecting rects merged until none intersect) and each rect is painted by tiny-skia into a pixmap of exactly that size (translated transform, so clipping is just the pixmap bounds and cost is proportional to damaged area). Then the pixels are swizzled into a retained 0x00RRGGBB store.
- Present: the store is copied into the softbuffer buffer only for the damaged rects plus the rects of the previous `age - 1` frames (softbuffer reuses buffers; `Buffer::age()` says how stale the one you got is, 0 means copy everything), then `present_with_damage(&rects)` tells the X server (shm) which regions changed.

## `--debug-overlay`

```
target/release/floor-cpu --scenario idle --debug-overlay --duration-secs 8 --out x.json
```

- Every frame the repainted rects are tinted with a per-frame colour (6-colour cycle) and get a 2 px border, so you see what was actually repainted this frame and how rects coalesce. The tint is drawn only into the softbuffer buffer, never into the retained store, and the previous frame's overlay rects are added to the next frame's damage so they are erased by a clean copy.
- HUD box top right: last frame draw ms (3x5 pixel digits, no font stack), number of repainted rects, and a bar chart of the last 60 frames' draw ms (green below 4 ms, red above).
- One line per frame on stdout: frame number, time, rect count, repainted area as percent of the window, draw ms, and the rect list (x, y, w, h).
- Scripted churn (only with the overlay, because the plain idle scenario must not animate): every 250 ms one step of 6 kinds (recolour button, move dialog = big overlap damage, grow progress, toggle checkbox, move slider thumb = two disjoint rects, show/hide tooltip), for 18 steps, then idle until the end. Real mouse hover also damages (old and new hovered node).
- Hit-test dump: left click prints the stack under the cursor; `--screenshot` and the JSON note `hit_dump_center` print it for (900,400):

```
hit-test at (900,400): 4 nodes under the point, topmost first
  z=26 tooltip           760, 380  200x60   RECEIVES INPUT
  z=24 dialog            710, 306  420x260  covered by tooltip
  z=9  panel-a           290,  90  620x380  covered by tooltip
  z=0  window-bg           0,   0 1600x900  covered by tooltip
```

Sample frame lines (Xvfb, release):

```
frame   0 t=  0.01s rects=1 area=100.0% draw=5.639 ms [(0, 0, 1600, 900)]
frame   2 t=  0.51s rects=1 area=  7.9% draw=0.575 ms [(700, 300, 430, 266)]
frame   5 t=  1.26s rects=2 area=  0.1% draw=0.063 ms [(520, 250, 28, 28), (568, 250, 28, 28)]
```

Headless: `floor-cpu --scenario idle --debug-overlay --screenshot out.png` runs 6 script steps and writes the last frame with its overlay to PNG (see TESTING.md).

## What this shows about a real toolkit

- Per-frame timing, "what was repainted", "what covers what" and a hit-test dump are about 150 lines when the core owns (a) a retained node list with stable z-order and (b) the single place where damage is generated. They are hard to add from outside a toolkit that hides one of those two.
- Damage must be generated at mutation time, not diffed after the fact, and the framework must be able to say why a rect is damaged (which node, which property); this prototype records only the rects, adding a `reason` string per push is trivial and would turn the overlay into a "why did this repaint" tool.
- GPU backends would need the equivalent: per-frame draw-call and vertex counts from the renderer, damage rects passed to the compositor (`present_with_damage` exists for the CPU path; on wgpu the equivalent is a scissor on the render pass plus `VK_KHR_incremental_present`/`wl_surface.damage_buffer`, which wgpu does not expose in the cross-platform API) and GPU timestamp queries (wgpu `Features::TIMESTAMP_QUERY`, not available on llvmpipe in a meaningful way).
- Known limits of the prototype: overlay tint persists on screen after the last frame until the next repaint of those rects (by design, the last repaint stays visible); no text (HUD is digits only); one z-ordered list, no clipping or scroll containers, so no "clipped by" reason in the hit dump; coalescing is greedy union (a moved node produces one rect covering both old and new positions when they overlap, two when disjoint).
