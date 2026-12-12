# Live change in dev (hot reload)

## Mechanism: GPUI's built-in `hot-reload` feature = Dioxus `subsecond` hot patching, driven by `dx` (dioxus-cli)

GPUI (the `gpui-pre` 0.3.12 snapshot, unchanged in 0.3.14) ships it: cargo feature `gpui/hot-reload` (enabled in debug builds only, `build.rs` requires `debug_assertions`) makes every `View::render` / `RenderOnce` call go through `subsecond::HotFn::current(..)`, connects to the `dx` dev server over a websocket (`src/hot_reload.rs`), applies the received jump table and calls `cx.refresh_windows()`. No code of mine is needed beyond `--features hot-reload` (`[features] hot-reload = ["gpui/hot-reload"]`).

Setup cost (measured here):
- `cargo install dioxus-cli --version =0.7.10 --locked --root .dx` (must match the `subsecond 0.7.10` in `Cargo.lock`): compiled in about 4 min on this loaded machine, binary in `spikes/gpui/.dx/bin/dx` (git-ignored).
- run: `DISPLAY=:97 .dx/bin/dx serve --hot-patch --linux --bin spike-gpui --features hot-reload --interactive false --open false "--args=--scenario idle --duration-secs 900"` (script `scripts/live_start.sh`).
- first dx build (dev profile, deps at opt-level 1, "fat" link, cold): 141 s; later restarts 4-24 s.
- `dx` builds into `target/dx/` and `target/desktop-dev/` (another full copy of all deps: several GB extra).
- Pitfall: `dx` watches the whole project directory; a log file or screenshot written inside the project dir triggers an endless rebuild loop (I hit this: 73k "pending file changes"). Keep logs outside the project.

## Measured edit-to-visible latency

Method: `scripts/live_edit.sh` edits `src/idle.rs` with a script, then polls an Xvfb screenshot (md5 of the top-left 1000x500 area, every 0.1 s) until it changes. App kept running (not restarted) between edits. Machine load average was 13-20 (other agents compiling), so numbers are pessimistic. dx itself reported "Hot-patching: src/idle.rs took 1.37-1.74 s".

| edit | edit-to-visible |
|---|---|
| change a string literal (label text) | 1.71 s |
| layout: `.p_4().gap_4()` -> `.p_8().gap_8()` | 1.95 s |
| color: wrap label in `div().bg(rgb(..))` | 1.51 s |
| logic: replace the label with a `format!` that runs an iterator sum | 1.65 s |
| add a new free function `banner()` and call it from `render` | 1.69 s (also fine as a separate patch) |
| add a field to the `Idle` view struct (state layout change) | BREAKS: the running process panics (`view.rs:185 called Result::unwrap() on an Err value: AnyView {... "spike_gpui::idle::Idle"}`, exit status 101) and `dx` reports the app exited; a manual restart is needed (about 4-24 s) |

What survives: edits inside function bodies (render code, helper functions, new functions, closures) of the app crate. What does not: struct/enum layout changes, changes to `main`/startup code that already ran (the patch only takes effect where code is re-entered; window creation is not re-run), and edits in dependency crates (gpui-component) are not watched.

State: because the view entity and its `InputState` etc. live on, UI state (focus, typed text, scroll) is kept across patches.

## Other options considered
- GPUI has no scripted/DSL hot reload; gpui-component has theme files (JSON themes can be reloaded by watching a file, `ThemeRegistry::watch_dir`) but no layout reload.
- Plain `cargo watch` + restart: incremental dev rebuild of this crate about 3-5 s here (release incremental 3-5 s as well, because the crate is tiny and deps are cached), plus app restart and loss of state.
- Inspector (`ctrl-shift-i` in debug builds, `window.toggle_inspector`) lets you edit a div's style live (JSON style editor), see DEBUG.md; changes are not written back to source.
