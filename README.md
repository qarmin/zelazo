# zelazo

A desktop-first GUI framework in pure Rust, built so that both people and AI agents can develop, test and debug an application quickly. It is its own core assembled from proven crates (taffy for layout, parley for text, vello_cpu as the CPU reference renderer, wgpu for the GPU, with glow (OpenGL ES 3 or 2) next to it for devices wgpu cannot drive, winit for windows, AccessKit for accessibility), not a layer over egui, iced or Slint.

Licensed under MIT OR Apache-2.0.

## Principles

- **Built for AI debugging as much as for people:** every frame is a typed tree with stable keys that can be read, driven and screenshotted without a human.
- **Tests are a first-class citizen:** the framework supports and encourages many kinds of tests and full-application scenarios that also measure performance.
- **Deterministic:** the CPU renderer is the reference; the same input gives the same pixels and the GPU is verified against it.
- **Strongly typed:** enums, constants and typed keys instead of magic strings and integers; problems are diagnostics, not panics.
- **Cheap to run and to build:** idle draws nothing, frames are incremental, pure Rust with small crates.

`docs/BEST_PRACTICES.md` section 1 lists these as short points an application can copy and track.

## What it is good at

- **AI debuggable UI.** A running application can be inspected and driven over a JSON-RPC / MCP control protocol (`tree`, `find`, `click`, `type`, `diff`, `wait`, screenshots) and every frame reports its stage times, so an agent finds a bug or a slow step from data instead of guessing. The same operations are available to tests through a headless harness. `docs/DEBUGGING.md` describes the loop.
- **Many kinds of tests and scenarios.** Harness tests of interactions, golden screenshots, structural tree diffs, an explorer and a monkey that click through the application, a mock version of an application with generated data, and full-application scenarios that walk through every screen like a user and record the time and frame stages of each step (`zelazo::test::StepRecorder`, `tools/perf`). A screen comparison server (`tools/data_storer`) keeps the baselines. See `docs/WORKFLOW.md`.
- **Deterministic rendering.** The CPU renderer is the reference: screenshots are identical on x86_64 and aarch64, and the GPU renderer is verified against it.
- **Diagnostics instead of panics.** Layout overflow, missing glyphs, wrong theme tokens, unnamed clickable nodes and similar problems are reported as coded diagnostics; a warning in a test is an error.
- **Fast iteration.** Small crates with a strict edit-rebuild budget, hot reload of the view, a mock mode for screens without services.
- **Low resource use.** An idle window draws nothing (0 frames) and frames are incremental, so a small change costs a small repaint. It runs without a GPU, and on a weak one through glow (OpenGL ES 2 or 3). Numbers and their conditions are in `docs/results/PERFORMANCE_ANALYSIS.md`.
- **Heavy content.** Virtualized lists and tables with huge row counts, a code editor for large files, multiple video streams with YUV conversion on the GPU.
- **Pixel-exact styling** when porting an existing design: literal borders, corners, dashes, text boxes with alignment and ellipsis, SVG assets.
- **Simple cross-builds.** Pure Rust, no C++ toolchain; aarch64 Linux and Windows are checked from Linux.

## Limitations

- Young and maintained by one person; APIs change, there is no external user base yet.
- A smaller widget set than Slint or Qt, no visual designer, no ecosystem of third-party components.
- Linux is the tested platform; Windows is only cross-checked and macOS is untested. A browser page (wasm32, wgpu on WebGPU or WebGL 2 or the CPU renderer on a canvas, `just web-test`) and Android work as a base.
- Input methods (IME) are tested only with synthetic input, not yet with ibus or fcitx.
- Building the view for thousands of widgets is costly without `ViewCx::memo`.

## Compared with other toolkits

A rough summary; measurements, code size, ecosystem, licensing and AI work are compared in depth in `docs/COMPARISONS.md`, `docs/results/DIFFERENCES_PERFORMANCE.md`.

| toolkit | model | where it is stronger than zelazo | where zelazo is stronger |
| --- | --- | --- | --- |
| egui | immediate mode, the whole UI rebuilt every frame | mature, large community, many examples, very fast to start | retained typed tree with stable keys, no id collisions, idle = 0 frames, incremental frames, deterministic screenshots, control protocol built in |
| iced | Elm (state, update, view) | larger community, COSMIC desktop behind it | same Elm model plus a richer widget set (tables, dock, charts, editors), AccessKit, AI control protocol, pixel-exact styling |
| Slint | declarative `.slint` DSL with Rust glue | most widgets out of the box, compiler for the DSL, live preview, embedded targets, commercial support | everything is plain Rust (no second language), huge lists and editors, video, deterministic testing harness |
| gpui (Zed) | entities plus elements styled like Tailwind | proven in a large editor, fast GPU renderer | headless tests and screenshots, a CPU reference renderer, IME and text input that work, AccessKit |

## Quick start

```sh
just setup                     # toolchains and cross targets (installs only what is missing)
just doctor                    # read-only check of the environment
just lint                      # formatting, clippy fixes, clippy with warnings as errors
just test                      # all tests
just examples/list             # the example applications
just examples/run gallery      # every widget in one window
```

More commands (cross builds, aarch64 under qemu, real windows under Xvfb, benchmarks, screen comparison) are listed by `just --list` and described in `docs/WORKFLOW.md`.

## Documentation

- `docs/DECISIONS.md` design decisions, general rules and open decisions - start here.
- `docs/ARCHITECTURE.md` crates, data flow, formats, diagnostics, determinism.
- `docs/BEST_PRACTICES.md` how to build and structure an application.
- `docs/WORKFLOW.md` everyday commands, adding a widget, a diagnostic code or a theme token.
- `docs/PROTOCOL.md` the control protocol; `docs/DEBUGGING.md` driving a running application, finding bugs, and keeping screens from regressing (pixels, tree and frame numbers).
- `docs/COMPARISONS.md` comparison with other toolkits and a feature matrix; `docs/results/` measurements; `docs/TODO.md` open work.
- `docs/MIGRATION_FROM_SLINT.md` and `docs/MIGRATION_FROM_EGUI.md` moving an existing application from Slint, egui (and iced, Qt) to zelazo.
- `docs/EXTERNAL_DEPS.md` problems in external dependencies.
- `spikes/` the toolkit measurements the design is based on (separate cargo projects, outside the workspace).
