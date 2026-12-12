# Testing GPUI apps with an AI in the loop

Everything below is implemented in `src/tests.rs` (+ `src/form.rs`, a small sign-up form: text input, checkbox, submit button, status label) and runs with:

```
cargo test --release -- --nocapture      # from spikes/gpui
```

(`--release` only so the already compiled release dependencies are reused; the test enables `gpui/test-support`, `gpui-base/test-support` and `gpui_platform/test-support` as dev-dependency features, which recompiles gpui once.)

## What the test does (one `#[test]`, 4 requirements)

| requirement | how | works here? |
|---|---|---|
| (a) render a named screen to PNG with no window server | `gpui::HeadlessAppContext::with_platform(text_system, assets, gpui_platform::current_headless_renderer)` then `capture_screenshot(window)` -> `image::RgbaImage` -> `.save("x.png")`. The renderer is `gpui_wgpu::WgpuHeadlessRenderer` (offscreen wgpu/Vulkan, no X/Wayland). | yes, with NO Xvfb (no `DISPLAY`); uses lavapipe here. Output is 2x scaled (480x320 logical -> 960x640 px) because the test platform scale factor is 2. |
| (b) compare two PNGs | `tools/compare.sh a.png b.png` (ImageMagick), called from the test. Identical screenshots: `0 614400 0.0000%`; after the interaction: `29820 614400 4.85%`. GPUI itself has no snapshot-assert facility; you compare images or assert on `Window::painted_quads()` / scene primitives. | yes |
| (c) click and type, assert by label/role/id | `gpui_base::test_support` (re-exported through gpui-component components): every gpui-component widget registers itself with AccessKit-derived semantics. `find(window, &[], &ElementId::from("subscribe"))` returns an `ElementSnapshot` with `role()`, `label()`, `value()`, `checked()`, `focused()`, `disabled()`, `bounds()`. The test clicks the centre of the bounds with `window.dispatch_event(MouseDownEvent/MouseUpEvent.to_platform_input(), cx)` and types with `window.dispatch_keystroke(Keystroke{key_char})` (this goes through the real input-handler path, `replace_text_in_range`). Asserts: checkbox `checked() == Some(true)`, status label text `"Hello Ada (subscribe=true)"` via `test_support::texts(window)`. | yes |
| (d) dump the UI element tree | `test_support::snapshots(window)` lists all observed elements (role + element path + label + value + bounds); the test writes it to `target/test-out/form_tree.txt`. Also available: `Window::debug_a11y_tree_json()` (full AccessKit tree as JSON, when the a11y tree is active), `window.painted_quads()` (raw quads incl. bounds, colors). | yes (text dump of observed widgets; plain `div`s and plain text are not in the tree unless they are gpui-component widgets or you add `.test_support()` / `aria` roles) |

## Measured

- warm run of the test binary (`cargo test --release`, test already compiled): about 0.35 s wall for the whole test (setup: `HeadlessAppContext` + fonts + theme + window = about 0.1 s; body: 2 screenshots + compare.sh x2 + tree dump + click + typing + click + click + screenshot + compare.sh = about 0.23 s). Exact numbers are in REPORT.md.
- first build of the test binary after the release build was about 45 s + 3 s incremental (gpui recompiled with `test-support`).

## Caveats found

- Checkbox check mark (SVG icon) is not visible in the headless screenshot (box is filled black but no tick), while the same widget shows the tick in the real X11 window. The headless renderer path seems not to rasterize the svg sprite for this icon; I did not dig further.
- `texts()` only records text painted by gpui-component text components (`Label`, buttons, ...), not raw `div().child("string")` text; use `Label`.
- Scale factor in headless mode is 2.0 (HiDPI); pixel coordinates in screenshots are 2x logical coordinates.
- `TestAppContext` + `#[gpui::test]` (deterministic executor, `VisualTestContext`, `simulate_keystrokes`, `simulate_click`, `run_until_parked`, `advance_clock`) also exists and is what Zed uses; it renders with a mock text system (approximate text metrics) and no pixels. `HeadlessAppContext` (used here) adds real text shaping and wgpu pixels. `VisualTestAppContext` (real platform window + test dispatcher) is documented as macOS only.
- Because `HeadlessAppContext` has no `simulate_*` helpers, the click/typing helpers in `tests.rs` call `Window::dispatch_event` directly (11 lines).
