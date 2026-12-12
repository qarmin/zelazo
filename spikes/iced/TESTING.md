# Testing iced apps headlessly (iced_test 0.14)

Code: `tests/form.rs` (one `cargo test` covering all four capabilities on the form in `src/form.rs`). Run: `cd spikes/iced && cargo test --test form -- --nocapture` (backend: `ICED_TEST_BACKEND=wgpu|tiny-skia`, default wgpu).

## What iced_test is
- `iced_test::simulator(element)` builds a `UserInterface` around any `Element` and a **headless renderer** (`iced_renderer::Renderer::new`, the same fallback type as the app: wgpu without a surface, or tiny-skia). No window server, no Xvfb needed. It bundles Fira Sans (feature `fira-sans`), so snapshots do not depend on system fonts.
- It is element-level: you drive a `view()` result, collect the `Message`s with `into_messages()` and feed them to your `update` yourself (Elm style). It does not run the whole `application` loop (there is also `iced_test::Emulator`/`.ice` script files + `iced_test::run`, a record/replay format used by the optional `tester` feature; not tried here).
- API: `find(selector)`, `click(selector)` (points at the centre of the visible bounds and simulates press/release), `point_at`, `tap_key`, `typewrite("text")`, `simulate(events)`, `snapshot(&theme)`, `Snapshot::matches_image(path)` / `matches_hash(path)`.
- Selectors (`iced_test::selector`): `&str` (matches a `text` widget's content or a `text_input`'s current value), `widget::Id`, `Point`, or any `FnMut(Candidate) -> Option<T>` closure (candidate kinds: Container, Focusable, Scrollable, TextInput, Text, Custom, each with bounds and visible bounds). There is no role/accessibility-name selector: only text content or an explicit `.id(..)`. Not every widget takes an id (e.g. `text` has none in 0.14: `text(..).id()` does not exist).

## The four capabilities
| need | how | status |
|---|---|---|
| (a) render a screen to PNG | `simulator(form.view()).snapshot(&Theme::Light)?.matches_image("tests/snapshots/name")` writes `name-<renderer>.png` (renderer = `wgpu` or `tiny-skia`) on first run, compares byte-exactly afterwards. Rendered at scale 2.0 (hard coded in `Simulator::snapshot`: 1024x768 logical -> 2048x1536). The `Snapshot` type has no public accessor for the pixels, so you only get "write if missing" + "equal?". | works, both backends, no X |
| (b) compare two PNGs | `tools/compare.sh a.png b.png` (ImageMagick) called from the test: empty vs filled form = 3947 of 3145730 px (0.1255%); identical = 0. The built-in `matches_image` is exact (no tolerance), so wgpu(llvmpipe) goldens and tiny-skia goldens are separate files and a driver/llvmpipe update will break wgpu goldens | works |
| (c) click + type + assert | `ui.click(Id::new("name")); ui.typewrite("Ada"); ui.click("I agree"); ui.click("Submit")`, then apply `into_messages()` to the model, rebuild the simulator, `find("Hello, Ada!")` | works |
| (d) element tree dump | `ui.find(|c: Candidate| { push(describe(c)); None })` visits every candidate (closure must be `Send`, so collect through `Arc<Mutex<Vec<_>>>`); output below | works, but only containers/text/text_input/focusable/scrollable/custom are visible: buttons, checkboxes, rows, columns do not appear as such (a button is a `container` + inner `text`), no widget type names, no tree depth/parent info |

Dump of the form after the scripted interaction:
```
container None [0,0 400x204]
text None [20,20 88x21] "Registration"
text_input Some(Id(Custom("name"))) [20,51 360x31] value="Ada"
focusable Some(Id(Custom("name"))) [20,51 360x31]
text None [20,92 74x21] "I agree"
container None [20,122 72x31]
text None [30,127 52x21] "Submit"
text None [20,163 78x21] "Hello, Ada!"
```

## Timing (warm, this machine under load average 8-20 from other agents)
`cargo test --test form` reports 1.2 s (tiny-skia) to 1.6-2.5 s (wgpu on llvmpipe) for the whole test (2 snapshots + 6 interactions + dump + 3 compare.sh calls). First run after a change adds the dev-profile compile (about 15 s incremental, 1m45s with a cold target for the iced_test deps).

## Honest limits
- wgpu headless works under llvmpipe/lavapipe without any display (confirmed: no DISPLAY set in `cargo test`); on a machine with no Vulkan the renderer falls back to tiny-skia only if you pick it (`ICED_TEST_BACKEND=tiny-skia`).
- Tests see the `view` function only: subscriptions, `Task`s, window events, real keyboard focus handling in the winit loop and IME are not exercised. A click on a `text_input` focuses it inside the simulator, so typing works, but there is no window-level focus.
- Whole-application screenshot of the running binary is done the other way: `tools/run_scenario.sh` takes an X screenshot (Xvfb) of the real window; there is no in-app `--screenshot` implemented in the spike (iced has `window::screenshot` Task, not wired up).
- AI-facing weakness: element identification is by text or manual ids; no stable semantic tree, no accessibility export (iced has no AccessKit integration in 0.14).
