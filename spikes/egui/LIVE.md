# Live change in dev: subsecond hot patching (dx 0.8.0-alpha.3 + subsecond 0.8.0-alpha.3)

Result: it works for an eframe/egui app, with no dioxus in the app. Edit-to-visible 0.9-1.3 s in a dev build.

## Setup cost

- `cargo install dioxus-cli --version 0.8.0-alpha.3 --locked` (the `dx` tool): about 10 minutes of compile on this loaded machine (niced background build, load 10-30), a 300+ crate tree. Installed into `tmp/dx/bin` (gitignored), not globally.
- In the app, behind a cargo feature (`hot`, default off): `subsecond` + `dioxus-devtools` dependencies, `dioxus_devtools::connect_subsecond()` at startup, `subsecond::register_handler(|| ctx.request_repaint())` so a patch repaints an idle window, and the hot UI code wrapped in `subsecond::call(|| ...)` (here `Idle::ui` -> `self.draw(ui, cx)`, see `src/idle.rs`, `src/main.rs`). ~10 lines.
- Run: `DISPLAY=:778 dx serve --hot-patch --platform linux --renderer native --bin spike-egui --features hot --interactive false --open false "--args=--scenario idle --duration-secs 900 --out tmp/hot.json"` (the `--args=...` form is required). dx builds into `target/dx/...`, first build 43 s (debug profile, `debug = 0`), later cached builds 1.5 s.
- dx connects to the app through a local websocket (env set by dx); the app only reacts if `connect_subsecond` ran.

## Measured edit-to-visible latency (`tmp/live_latency.sh`: sed the source file, then poll Xvfb screenshots of the top 1600x420 px every ~100 ms until the md5 changes; includes screenshot overhead of up to ~0.1-0.2 s)

| edit in `src/idle.rs` | latency | dx log |
| --- | --- | --- |
| text of a heading | 1.06 s | patch took 874 ms |
| add a widget (`ui.label("added row")`, layout change) | 0.89 s | |
| change a colour (`ui.colored_label(Color32::RED, ..)`) | 1.29 s | |
| call a new, not yet defined function -> compile error | no change, error in dx log, app keeps running the old code | `Build failed` |
| then define that function (new fn) | works, text from the new function visible (~1 s) | patch 782 ms |
| add a field to the state struct (`Idle`) and show it | **broke**: heading showed `5401214976` garbage and another widget's state flipped (checkbox unchecked); no crash in the seconds observed. Reading memory outside the old allocation = UB | patch 832 / 930 ms |

All edits were made while the app was running a 900 s idle scenario on Xvfb with llvmpipe; machine load was 10-20 from other agents, so the 0.9-1.3 s are pessimistic.

## What survives / what breaks

- Survives: function bodies in the tip crate (widget layout, colours, text, logic, new free functions, closures), as long as the code runs inside a `subsecond::call` and is reached through static calls. App state (struct instances) is kept.
- Breaks: changing the size/layout of a struct that already exists in memory (above), new enum variants of live values, anything behind dynamic dispatch the old vtable points to (the scene is a `Box<dyn Scene>`, so the hot call is made inside `Idle::ui` and not from the shell), statics' initialisers, thread locals in the patched crate (reset), edits in other workspace crates (only the "tip" crate, the one with `main.rs`, is patched; a `lib.rs` + `main.rs` split does not patch sensibly).
- Only debug builds (subsecond is compiled out without `debug_assertions`); dx needs a `--features hot` build with its own linker wrapper, so the binary is different from the benchmark binary.
- Not tried: Linux with the `--fullstack`/other renderers, reload while the stock editor/list scenarios hold large data (state kept, but see the struct limitation), egui's own theming reload (egui has no hot-reload of styles/layout files; no DSL).

Other mechanisms (not tried): `cargo watch` + restart (0.6-1.0 s warm dev rebuild per the production notes, loses state); `egui_inspection` can inject events to rebuild state after a restart.
