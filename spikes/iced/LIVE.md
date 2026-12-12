# Live change in dev (iced 0.14)

## Mechanism
iced 0.14 ships hot reloading as the cargo feature `hot` (`iced/hot` -> `iced_debug/hot` -> dep `cargo-hot-protocol`, which wraps `subsecond` 0.7, the Dioxus hot-patching engine). The `Application` wrappers call `iced_debug::hot(|| ...)` around `update`/`view`/`title`/`subscription`/`theme`/`style`, so only code reachable from those entry points gets replaced. Setup:
1. `cargo install cargo-hot` (crates.io `cargo-hot` 0.1.1, "very experimental", fork of the dioxus-cli linking logic). Install took 3 min (24 cores, nice'd, other builds running).
2. In `Cargo.toml`: `hot = ["iced/hot"]` (the `hot` feature implies `debug`, so the debug/devtools code is also compiled in).
3. `CARGO_TARGET_DIR=target-hot cargo hot --bin spike-iced --features hot -- --scenario widgets ...` (own target dir because cargo-hot builds with its own rustc/linker wrapper, `-Clink-dead-code`, `-Csave-temps`).
No code changes in the app were needed (the `iced::application` builder does the wrapping).

## Measured
- First `cargo hot` build (cold, dev profile, 458 crates): 2m41s of compile (plus waiting for the cargo package-cache lock held by other agents). `target-hot/` = 2.5 GB.
- Restart build after a source change: 1.65-4.5 s.
- The watcher only reacts to in-place data writes (`notify` `Modify(Data)`) of `.rs` files under the crate's `src/`: `sed -i` (which replaces the file via rename) is silently ignored; editors that write in place work. Found by experiment: my first 54 s "edit -> visible" wait was this.
- Patch step on an in-place edit: cargo-hot prints `Patching spike-iced ...` and `Finished ... in 0.4-0.9 s`.
- Result in my attempts: after the first patch the app showed the toast **"Types have changed. Restart to re-enable hotpatching."** and the edited text did NOT appear on screen, even for a pure string-literal change (`"Idle scenario: static form"` -> `"Idle scenario: HOT ONE"`), reproduced in 3 separate fresh starts (the toast was already on screen after the first in-place edit each time). Subsequent edits were patched (0.4-0.5 s each) but nothing changed visibly (window stayed with the old text; verified with screenshots). So: edit-to-visible latency = never, in this setup.
- Likely cause (unverified): the UI code lives in the library half of a lib+bin package (`spike_iced` lib, thin `main.rs`), and the app opens the `iced_debug` connection / patch table on the binary side; iced's own examples are single-file binaries. I did not have budget to restructure into a single crate to test this hypothesis. Also possible: `--scenario widgets` main loop with a custom `Widget` (Probe) in the tree changes type layouts. Treat "iced hot reload works" as unproven by this spike, not as disproven.
- What the feature is documented to cover (from the source, not measured): edits to bodies of functions called from `view`/`update` (layout, colours, text, logic); adding fields/types or changing struct layout is reported as "types changed" and needs a restart; `Task`s/subscriptions already running keep old code.

## Fallback that works
Plain `cargo run` incremental dev rebuild + relaunch: 0.8-1.6 s per the iced-reference notes; here `cargo hot` restart build 1.65-4.5 s. State is lost on relaunch (scenario flags help to re-enter the same screen).

## Verdict
Setup cost: one extra `cargo install` + a feature flag, 2.5 GB extra target dir. Works as a dev loop only if it patches; here it failed. Fall back to fast incremental rebuild. Hot reload needs an in-place-writing editor.
