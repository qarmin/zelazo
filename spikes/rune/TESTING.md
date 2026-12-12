# Testing Rune apps without a display (and as an AI)

Everything below was run on this machine with no GPU and no display (`env -u DISPLAY -u WAYLAND_DISPLAY`): wgpu falls back to lavapipe, the headless renderer never opens a window, so no Xvfb is needed for tests. Xvfb is only needed for the windowed runs (`tools/run_scenario.sh`).

## What the framework gives you (all verified here)

Rune apps are headless by construction: the same `Runtime` that drives a window is driven by a virtual clock and scripted input, and the same renderer draws into an offscreen texture. `rune::App::args([..])` (or the process argv when you call `rune::run`) selects it. This spike forwards `SPIKE_RUNE_ARGV` to Rune because the spike CLI owns the process argv (`--out`, `--duration-secs` clash with Rune's own flags).

| need | how | notes |
|---|---|---|
| render a named screen to PNG | `SPIKE_RUNE_ARGV="--snap out.png --scale 1 --size 800x600" target/release/spike-rune --scenario idle` | `--scene NAME` picks `AppSpec::scenes` entries, `--at T` picks a virtual time, `--theme dark\|light`, `--list-scenes`, `--crop`, `--strip` (frame strips), `--video out.mp4` (needs ffmpeg), `--html out.html` (static HTML/CSS export, no GPU) |
| compare two PNGs | `spikes/tools/compare.sh a.png b.png` | Rune has no image-diff tool of its own for app screens (`rune-ref` is a reference renderer for the framework's own goldens, `RUNE_BLESS=1` rewrites golden files) |
| click / type / scroll by element key | `--script s.json` (events `tap`, `type`, `key`, `drag`, `wheel`, `scroll`, `double-click`, `paste`, `menu-pick`, `file-dialog`, `resize`, `mark`, ...), element addressed by `"key"` (or a key path `slider/knob`) or by `x,y` | virtual clock, so it is deterministic; script output feeds `--snap --at T` or `--frames N --out dir/` |
| dump the element tree | `--tree tree.json` | per element: key, path, role, label, text, presented rect, target rect, visible (clipped) rect, opacity, fill/text colour, hover/press, focus, moving; plus the AccessKit tree under `"accessibility"` with names, roles, actions, text values and selection |
| in-process kittest-style | `Runtime::new(state, view, size, Env)`, `rt.frame(dt)`, `rt.find(key)`, `rt.pointer_down/up`, `rt.key(KeyEvent)`, `rt.ime(..)`, `rt.elements()`, `rt.accessibility_json()`, `rt.presented(key)` | pure CPU, no GPU, microseconds per step; see `src/tests.rs` |
| motion lint | `rune::motion_gate` records a runtime frame by frame in `cargo test` and fails on pops, jumps, flicker (allow-list with reasons) | framework feature, not exercised here |

## The cargo test (`cargo test`, 4 tests in `src/tests.rs`)

On the small form in `src/form.rs` (text input, 3 buttons, checkbox, 2 switches, slider, radio group, select, segmented control, progress):

1. `click_by_key_changes_state_and_label`: clicks `save` twice by element key, asserts the state and that the badge text node reads `clicks: 2` (found through `rt.elements()`), clicks the checkbox.
2. `typing_reaches_the_focused_text_input`: clicks the input by key, types `ab` as `Key::Text` events (the same route a window uses), asserts `TextEdit.text`.
3. `element_tree_dump_has_roles_and_labels`: dumps keyed/labelled elements with role and rect to `tmp/form-tree.txt` and asserts roles `switch`, `slider`, `checkbox`; asserts the AccessKit JSON names the Wifi switch.
4. `headless_png_is_deterministic`: renders the form to PNG twice with `--snap` (in-process headless GPU path), runs `tools/compare.sh`, asserts 0 differing pixels.

Result, run as `env -u DISPLAY -u WAYLAND_DISPLAY cargo test` (no display at all): `4 passed; 0 failed; finished in 0.39 s`, `0.53 s` wall for the whole `cargo test` invocation when warm (two runs, machine load average ~4 at that moment; the first run of the day measured 1.04 s test time at load 20 to 50). First run after a code change adds the dev-profile compile of the spike (about 3 to 60 s incremental, 1 min 48 s from clean). One headless CLI render of the same form with a 5-event script plus `--tree` takes 0.75 s wall (`time` around the release binary; 91 virtual frames, GPU init 198 ms, first frame 433 ms on lavapipe); the framework's own examples render headless in 0.22 to 0.44 s (`hello`, `todo`, `settings`, `kit-gallery --scene ...`, 131 gallery scenes listed by `--list-scenes`).

## Example session an agent can copy

```sh
cd spikes/rune
cat > tmp/cli/click_type.json <<'J'
{"events": [{"t": 0.2, "type": "tap", "key": "save"}, {"t": 0.6, "type": "tap", "key": "name"}, {"t": 0.8, "type": "type", "text": "xy"}]}
J
SPIKE_RUNE_ARGV="--snap tmp/cli/a.png --scale 1 --size 800x600 --at 1.5 --script tmp/cli/click_type.json --tree tmp/cli/tree.json" \
  target/release/spike-rune --scenario idle --duration-secs 1
# tree.json -> accessibility -> ... {"key":"input","name":"Name","role":"text-input","value":"Adaxy"}
```

## Honest limits

- Works under llvmpipe/lavapipe with no display: PNG, tree, scripts, strips. The pixels are lavapipe's; they are deterministic between two runs on this machine (0 of 480000 pixels differ), but text rasterisation is Rune's own (Windfoil/skrifa) so they should not drift with the system font stack, except for the font used for `Family::SystemMono` (fontconfig).
- Needs `libxkbcommon-x11` only for windowed runs, not for `--snap` (the README says so; windowed runs worked here under Xvfb).
- Selectors are keys (`.key("save")`) and AccessKit roles/labels; a widget without a key is reachable by x,y or by walking the tree, so apps must key what tests touch. rune-kit keys its inner parts (`label`, `value`, `icon`, `control`) which are not unique in the whole tree: use key paths like `"name/value"`.
- Not covered by the in-process API: OS-level IME and clipboard (scripted `paste` and `Runtime::ime` stand in), native menus (macOS only), file dialogs (scripted), video playback (headless has none).
- Rune says the goldens (`RUNE_BLESS=1`) are done with feature-off builds; hot builds are not pixel identical.
