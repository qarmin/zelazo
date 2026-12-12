# zelazo

A desktop-first GUI framework in pure Rust, built so that both people and AI agents can develop, test and debug an application quickly. It is its own core assembled from proven crates (taffy for layout, parley for text, tiny-skia as the CPU reference renderer, wgpu for the GPU, with glow (OpenGL ES 3 or 2) next to it for devices wgpu cannot drive, winit for windows, AccessKit for accessibility), not a layer over egui, iced or Slint.

Licensed under MIT OR Apache-2.0.

## What it is good at

- **AI-drivable and testable UI.** Every frame is a typed tree of nodes with stable keys. A running application can be inspected and driven over a JSON-RPC / MCP control protocol (`tree`, `find`, `click`, `type`, `diff`, `wait`, screenshots), and the same operations are available to tests through a headless harness. `docs/AGENTS.md` describes the loop.
- **Deterministic rendering.** The CPU renderer is the reference: screenshots are identical on x86_64 and aarch64, and the GPU renderer is verified against it. Golden screenshots, structural tree diffs and a screen comparison server (`tools/data_storer`) catch regressions.
- **Diagnostics instead of panics.** Layout overflow, missing glyphs, wrong theme tokens, unnamed clickable nodes and similar problems are reported as coded diagnostics; a warning in a test is an error.
- **Fast iteration.** Small crates with a strict edit-rebuild budget, hot reload of the view, a mock mode for screens without services.
- **Heavy content.** Virtualized lists and tables with huge row counts, a code editor for large files, multiple video streams with YUV conversion on the GPU, incremental frames (only changed nodes are laid out, painted and uploaded), idle windows draw nothing.
- **Pixel-exact styling** when porting an existing design: literal borders, corners, dashes, text boxes with alignment and ellipsis, SVG assets.
- **Simple cross-builds.** Pure Rust, no C++ toolchain; aarch64 Linux and Windows are checked from Linux.

## Limitations

- Young and maintained by one person; APIs change, there is no external user base yet.
- A smaller widget set than Slint or Qt, no visual designer, no ecosystem of third-party components.
- Linux is the tested platform; Windows is only cross-checked and macOS is untested.
- Input methods (IME) are tested only with synthetic input, not yet with ibus or fcitx.
- Building the view for thousands of widgets is costly without `ViewCx::memo`.

## Compared with other toolkits

A rough summary; measurements, code size, ecosystem, licensing and AI work are compared in depth in `docs/differences.md`, `docs/differences_performance.md` and `docs/research/`.

| toolkit | model | where it is stronger than zelazo | where zelazo is stronger |
| --- | --- | --- | --- |
| egui | immediate mode, the whole UI rebuilt every frame | mature, large community, many examples, very fast to start | retained typed tree with stable keys, no id collisions, idle = 0 frames, incremental frames, deterministic screenshots, control protocol built in |
| iced | Elm (state, update, view) | larger community, COSMIC desktop behind it | same Elm model plus a richer widget set (tables, dock, charts, editors), AccessKit, AI control protocol, pixel-exact styling |
| Slint | declarative `.slint` DSL with Rust glue | most widgets out of the box, compiler for the DSL, live preview, embedded targets, commercial support | everything is plain Rust (no second language), huge lists and editors, video, deterministic testing harness |
| gpui (Zed) | entities plus elements styled like Tailwind | proven in a large editor, fast GPU renderer | headless tests and screenshots, a CPU reference renderer, IME and text input that work, AccessKit |
| Qt / Svelte + Tauri | QML + C++, or HTML/CSS in a WebView | huge ecosystems, designers, documentation | single pure Rust binary, no WebView or C++ toolchain, predictable memory and frame times |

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

- `docs/DECISIONS.md` design decisions and general rules - start here.
- `docs/ARCHITECTURE.md` crates, data flow, formats, diagnostics, determinism.
- `docs/GUIDE.md` and `docs/APP_STRUCTURE.md` how to build and structure an application.
- `docs/WORKFLOW.md` everyday commands, adding a widget, a diagnostic code or a theme token.
- `docs/AGENTS.md`, `docs/PROTOCOL.md`, `docs/DEBUGGING.md` driving and debugging a running application.
- `docs/DEBUG_AND_REGRESSION_GUIDE.md` all debugging switches in one place and how to keep screens from regressing.
- `docs/SCREEN_COMPARISON.md` pixels, tree and frame numbers as descriptions of a screen, `just screens`.
- `docs/FEATURES.md` what is done, `docs/ROADMAP.md` open work, `docs/OPEN_QUESTIONS.md` decisions waiting for the maintainer.
- `docs/differences.md`, `docs/differences_performance.md`, `docs/performance_analysis.md` comparison with other toolkits.
- `spikes/` the toolkit measurements the design is based on (separate cargo projects, outside the workspace).
