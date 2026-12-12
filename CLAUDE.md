# zelazo

Desktop-first GUI framework in pure Rust (MIT OR Apache-2.0). Goals: fast compilation and iteration, a UI that an AI can test and drive (screenshots, `tree.json`, control by key or index), large lists and editors, many video streams, simple cross-builds, very good debuggability. It is its own core built from crates (taffy, parley, tiny-skia, wgpu, winit, AccessKit), not a layer over egui or Slint. `README.md` has the strengths, limitations and a comparison with other toolkits.

## How it works, in short

- An application is Elm-style: state, `Msg`, `update(msg) -> Task<Msg>`, `view(cx) -> Element<Msg>` (`zelazo-app`). Widgets are functions returning `Element` (`zelazo-widgets`); every node has a stable key used by tests and the control protocol.
- The view becomes an IR tree (`zelazo-ir`), laid out by taffy (`zelazo-layout`, flex/block/grid, f64 scrolling), turned into a display list (`zelazo-scene`) and painted by the CPU reference renderer (`zelazo-raster-cpu`) or the GPU renderer (`zelazo-gpu`, verified against the CPU). Only `zelazo-shell` and `zelazo-gpu` know about windows and the GPU.
- Frames are incremental: changed nodes are detected by digest, and layout, scene and renderers redo only those. Every harness frame in tests is checked against a from-scratch computation (`E-APP-005`); `ZELAZO_LAYOUT_MEMORY=0` disables the memory.
- Problems are `Diagnostic`s with codes, not panics. A running app speaks JSON-RPC / MCP (`zelazo-protocol`); the headless test harness (`zelazo-test`) offers the same operations.

## Where things are

- `docs/DECISIONS.md` all design decisions and general rules; **start here**.
- `docs/ARCHITECTURE.md` crates, data flow, formats, diagnostics, determinism.
- `docs/WORKFLOW.md` `just` commands, how to add a widget, a diagnostic code, a token, a screen state; pitfalls that already cost time.
- `docs/BEST_PRACTICES.md` the recommended way to build an application: features, repository layout, real and mock builds, the `justfile` vocabulary, code style, verification with data_storer, rules for agents to copy into an application's `CLAUDE.md`.
- `docs/GUIDE.md` how to build an application; `docs/APP_STRUCTURE.md` how to split a large application into crates and test a screen without services.
- `docs/AGENTS.md` the path for an agent driving an app (`tree` with a filter, `find`, `diff`, `wait`, what errors mean); `docs/PROTOCOL.md` the control protocol; `docs/DEBUGGING.md` how to hunt a bug in an application.
- `docs/DEBUG_AND_REGRESSION_GUIDE.md` every switch for looking into an application (options, environment variables, protocol by question) and the practice against regressions (reproducible screenshots, a screen for every widget state, comparing pixels, tree, numbers and renderers, what to do with a difference).
- `docs/SCREEN_COMPARISON.md` pixels, tree and frame numbers as descriptions of a screen, `just screens` with `tools/data_storer` (address from `DATA_STORER`, default `127.0.0.1:8787` and the docker gateway).
- `docs/FEATURES.md` what is done; update it when a feature is finished. `docs/ROADMAP.md` only open work: when an item is finished or dropped, delete it from ROADMAP in the same commit (the finished feature goes to FEATURES), never mark it "DONE" or append progress logs there. `docs/OPEN_QUESTIONS.md` questions to discuss with the user.
- `docs/differences.md`, `docs/differences_performance.md` (generated), `docs/performance_analysis.md` comparison with other toolkits; `docs/research/RENDERING_EGUI_VS_ZELAZO.md` how egui and zelazo draw a frame, group by group; `docs/research/`, `spikes/` (outside the workspace) the original research and measurements.
- `TO_REPORT.md` problems in external dependencies and tools still to report upstream, with where to report each and the place of its workaround; `docs/DEPENDENCY_NOTES.md` what is not to report: pitfalls, fixes waiting for a release, spike notes.
- `crates/zelazo-*` the framework; `examples/*` example applications (`just examples/list`, `just examples/run <name>`, hot reload `just examples/dev <name>`); `tools/` scripts (window tests under Xvfb, qemu aarch64, build times, benchmarks, `tools/visual`), `tools/data_storer` a separate crate for screen comparison.

## Rules

- Talk to the user in Polish, times in Europe/Warsaw. Everything in the repository (docs, comments, commit messages, scripts) is in English only.
- Keep this file general: what the project is, where things are, how to work. No test counts, timings, dated progress logs or lists of recent features - those belong in `docs/FEATURES.md`, `docs/ROADMAP.md` and commit messages.
- Always the newest dependencies: `cargo add`, then `cargo upgrade --incompatible allow --dry-run` and `cargo update`; read APIs from sources in `~/.cargo/registry/src`, not from memory.
- Style: skill `rust-style-guide`, configuration: `rust-setup`. Files up to 500 lines. `unwrap` only in tests. Comments only for a non-obvious "why". Only the plain hyphen `-`, never em or en dashes. No hard-wrapped prose.
- After each change run only `just lint`. Full tests, `just check`, `just cross`, `just test-aarch64` and `just test-window` only when the user asks (they take long); testing a single crate is fine when a behavior change needs it.
- `Cargo.toml` without workspace inheritance: package fields explicit, internal dependencies `{ path = "../zelazo-x", version = "0.1.0" }`; only `[lints] workspace = true` stays.
- Golden screenshots are refreshed only deliberately (`UPDATE_GOLDEN=1`) and after looking at the PNG.
- A warning in tests is an error (exceptions explicitly via `allow(Code::...)`). A panic in the UI layer is a bug; use a `Diagnostic` instead.
- No backward compatibility before release: zelazo is an unreleased 0.1, so change any API, IR, protocol or data format freely whenever it makes the design better, without keeping old names, readers or shims and without bumping format versions. Formats still carry a version number and reject unknown fields. From 0.2 on, breaking changes stay allowed but get described in a changelog.
- Commit locally after each finished unit of work with a green `just lint`. Never push or open PRs without being asked. `tmp/` is ignored (one-off scripts, results).
- Every bug, gap or inconvenience found in an external dependency or tool goes into `TO_REPORT.md` right away (project and version, where to report, what is wrong, minimal example or place of the workaround, status); a pitfall that is not a bug, or an entry already reported or fixed upstream, goes to `docs/DEPENDENCY_NOTES.md` with the same number. Never report anything upstream on your own.
- No "import guards" in tests (`let _ = ...` only to use an import); remove unused imports.
- The framework is exercised by porting a large touch application of a device (a separate repository). Only general needs land here; application specifics stay in the port.
