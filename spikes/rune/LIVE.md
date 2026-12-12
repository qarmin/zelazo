# Live change in dev (Rune)

Mechanism tested: Rune's `hot` feature (subsecond hot patching through the Dioxus CLI `dx` 0.7.10 devserver), launched by `vendor/rune/scripts/rune-dev --local`. All numbers are real, measured here with Xvfb screenshots, on a machine shared with other agents (load average 8 to 20 during these runs, 24 cores, no GPU, window drawn by lavapipe). Raw runner: `tmp/hot_measure.sh` (applies a `sed` edit, takes `import -window root` screenshots every ~50 ms, prints seconds until the screenshot differs).

## Setup cost

- `dx` is not on crates.io as a small tool: use the official prebuilt binary (`DioxusLabs/dioxus` release v0.7.10, `dx-x86_64-unknown-linux-gnu.tar.gz`, 33 MB, extracts to an 83 MB `dx`). `RUNE_DX=/path/to/dx` points the launcher at it. Building `dioxus-cli` from source was not attempted.
- The app crate needs `[features] hot = ["rune/hot"]` and nothing else. The launcher supplies a `rune-hot` cargo profile (dev, debug 0, incremental) with `--config` when the crate has none. A dev-profile spike (`[profile.dev.package."*"] opt-level = 1`) is what ran.
- Gotcha 1: the launcher mirrors the app crate and its path dependencies into `~/.cache/rune-dev/<hash>` (I redirected it with `XDG_CACHE_HOME`) and does not handle a path dependency on the whole Rune workspace (`cargo metadata` in the mirror fails because workspace members are missing). It expects Rune as a **git dependency**. The main spike (`spikes/rune/Cargo.toml`) uses a path dependency, so hot patching runs on a separate tiny crate `spikes/rune/hot-demo` (the form view from `src/form.rs`, `rune` and `rune-kit` as `git = "file://.../vendor/rune", rev = fca5ad7..., plus Rune's `[patch.crates-io]` list in the same git form`).
- Gotcha 2: the launcher compiles into `vendor/rune/target/live-edit-build` (1.6 GB for this one tiny app, not in the spike's own `target/`) with `CARGO_BUILD_JOBS=2`, so a cold first build is slow. Measured: the launcher printed `Build completed successfully in 79.23s` for the app after the dependencies had already been compiled once by an earlier aborted start (the very first cold build was not timed cleanly; expect several minutes at 2 jobs). In two of my launches (stdin `/dev/null` under `setsid nohup`, and a start while the Xvfb display was not up yet) `rune-dev` printed `Serving your app` and then the whole thing went away without an error; starting it with `< /dev/zero` against a running Xvfb worked every time, so run it from a script that does that (`tmp/hot_start.sh`).
- Gotcha 3: `dx serve` with `--platform server` prints `Serving your app` before it builds anything; there is no per-file progress in non-interactive mode, check the process list or the screenshot.

## Edit to visible latency (hot patch, window under Xvfb, `src/view.rs` in `--patch`)

| edit | result | seconds, edit to changed pixels |
|---|---|---|
| change a label string (`Settings form` to `... v2`) | patched live | 1.16 |
| change a label string again | patched live | 1.10 |
| layout: `.padding(24.0)` to `.padding(48.0)` | patched live | 1.01 |
| colour: title `.color(k.c.text_base)` to `k.c.border_focus` | patched live | 1.03 |
| view logic: `format!("clicks: {}", s.clicks)` to `s.clicks * 2 + 7` | patched live | 1.03 |
| compile error in the view (`s.clicks * "x"`) | `cargo` error printed in the dx log, app keeps the last good view | n/a |
| fix the compile error | recovers by itself | 1.13 |
| handler closure body (`s.clicks += 1` to `+= 5`) | patch accepted in 1.0 s (`Hot-patching: took 732-915 ms`), but the click could not be delivered by `xdotool` in Xvfb without a window manager, so the new handler's effect was not observed | untested |
| add a new helper `fn` next to the view | **refused**: `restart needed: declaration, state schema, signature, startup code or persistent macro changed`; the session keeps the old code, nothing is applied until the launcher is restarted by hand | n/a |
| edit `src/main.rs` (not in `--patch`) | launcher prints `restart needed: external/src/main.rs` and `restarting with the new build`; **the automatic relaunch failed here twice** with `mold: fatal: .../libdeps-<hash>.a: unknown file type` (a 0-byte archive left in `vendor/rune/target/live-edit-build/.../rune-hot/`; the app window went away). After deleting that file and starting the launcher again by hand the incremental rebuild finished in 3.3 s (`Build completed successfully in 3.27s`, app relaunched 3.9 s after the start) | n/a |

Patch time reported by dx itself is 730 to 915 ms per patch; the rest of the ~1.0 to 1.2 s is the file watcher, the guard process, the screenshot polling (each `import` takes ~50 to 100 ms here) and one frame. Spring and scroll state survive a patch by design (state lives in the runtime, "Over ten edits per example, spring positions and velocities stay exact" in the README); the form state (typed text, counters) stayed in place across all patches here.

## What survives and what does not

- Survives: bodies of the view function (and `poll`/`on_key` bodies: README says they go through the patch table too), layout, colours, text, element tree shape, logic inside the view. The edit must be in a file named by `--patch`.
- Restart: any declaration, struct field, signature, import, constant, impl method, new function, startup code (`init`, `setup`), dependency change. The guard (`tools/rune-dev-guard`, a Rust parser) rejects these before dx sees them, so a half-applied edit cannot crash the app. A view that panics after a patch falls back to the startup view automatically (README, "If a patched view panics").
- Only `fn` items and closures that capture nothing are patched; closures that capture "run as built" (README, Playground notes). `scripts/rune-dev` also needs Python 3.11+ (`tomllib`, `PurePosixPath.full_match` needs 3.13).
- Hot builds are not pixel-identical to feature-off builds (README: "Goldens use feature-off builds").

## Other live-edit mechanisms in the repo (read, not exercised in depth)

- `rune-luau` (`examples/luau-panel`): Luau scripts with `Script::watch` (feature `watch`) reloading a folder on save, for apps that want a scripted UI panel. Needs a C++ toolchain for Luau. Not built here.
- `rune-knobs`: a dev-only live tuning panel (Cmd+Shift+K) with sliders for named `f32` values, presets and "copy as code"; values are plain constants in release builds.
- `--snap-on-patch FILE --hot-control control.json` renders a PNG and the element tree after every patch headlessly (no window), and takes `tap`/`scroll`/`pause`/`step` requests, which is the agent-friendly form of the loop; it was not run here.
- `scripts/web-build.sh --watch` for the web target (not tried).
