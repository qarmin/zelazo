# Best practices: how to build an application on zelazo

The recommended way of building an application, for people and for agents writing code in it. It does not repeat the details: `GUIDE.md` has the API and its pitfalls, `APP_STRUCTURE.md` the layers, `DEBUG_AND_REGRESSION_GUIDE.md` the switches, `SCREEN_COMPARISON.md` the comparison tooling. This file says what to choose and in which order, so that every application ends up looking the same and an agent that has never seen it knows where things are. Copy the "Rules for agents" section into the `CLAUDE.md` of the application.

## 1. Principles

1. **The view is a function of the state.** A click is a message, only `update` changes anything. No state is hidden in widgets or in statics.
2. **Everything is addressable.** Every node has a stable key (a constant, see section 5), a role and a name. What an agent can find, a test can find.
3. **A screen is data.** Every state worth looking at has an id in a registry (`--screen <id>`) and runs on placeholder data, so one id is one screenshot, one tree and one row of the comparison.
4. **The real world is behind a trait.** The GUI never calls a service, the disk, the network or the system. It reads a snapshot and sends intents (`APP_STRUCTURE.md`), so a mock can take the place of the machine.
5. **Safe by default for the one who experiments.** The mock build cannot change anything outside its own process, so a person or an agent may click everything, including delete (section 4).
6. **Problems are `Diagnostic`s, not panics.** Tests treat a warning as an error; fix the cause, and use `allow(Code::...)` only with a reason.
7. **Cheap to build.** Take only the features the application uses (section 2) and keep `just lint` as the only check after a change.

## 2. Dependencies and features

One dependency, `zelazo`, which re-exports the crates and forwards the cargo features of the shell:

```toml
[dependencies]
zelazo = { path = "../zelazo/crates/zelazo", version = "0.1.0", default-features = false, features = ["wgpu", "cpu", "x11", "wayland", "protocol", "svg"] }
```

- Without `default-features = false` you get `desktop`: every renderer, the clipboard, both display servers, the Adwaita title bar, system fonts, JPEG and TIFF, SVG and `live`.
- A device with a known GPU takes one renderer (`wgpu`, or `glow` for old OpenGL drivers) and `cpu` as the last resort; a kiosk without a clipboard leaves out `clipboard`; a tool for agents on a server may take `cpu` only. At least one renderer and, on Linux, one display server are required (the build says so).
- Off by default and worth asking for: `accessibility` (a screen reader; about 2.5 MB of D-Bus code on Linux), `system-preferences` (the desktop's dark mode), `hotpatch` (development only), `mock` (section 4, the application's own feature that turns on `zelazo/mock`).
- Always the newest versions: `cargo add`, then `cargo upgrade --incompatible allow --dry-run` and `cargo update`. Read the API from the sources in `~/.cargo/registry/src`, not from memory.

## 3. Layout of the repository

A small application is one crate with `impl App` (`examples/editor`). Once screens or people multiply, split it as `APP_STRUCTURE.md` says:

```
app/
  justfile              the commands below, the only entry point
  Cargo.toml            workspace, [workspace.lints], profiles
  crates/
    model/              data types and rules, no I/O, no zelazo
    services/           traits, Snapshot, Intent, the real implementations and the mocks (feature `mock`)
    widgets/            the application's look on zelazo primitives, its theme and tokens
    screens-<group>/    state, Msg, update, view, a preview binary, tests
    app/                the binary: shell, navigation, all groups, the command line
  scenarios/            recorded or written runs of the services (JSON)
  tmp/                  scratch, ignored by git
```

Rules of the split: the model and the services do not know zelazo; a screen group does not know the message type of the application; the binary is the only place that knows every group.

## 4. Two applications from one code: real and mock

The same binary can run in two modes, and the mode is chosen when it is built and started, never inside a screen.

| | **real** | **mock** |
|---|---|---|
| build | default | `--features mock` |
| services | the real ones: disk, network, device | `Scenario`-driven or in-memory fakes, deterministic clock |
| side effects | yes | none outside the process (see below) |
| for | users, release, the device | developing the GUI, agents, demos, screenshots, CI |
| started by | `just run` | `just run-mock` |

How to arrange it:

1. **A trait per service**, `Snapshot` out, `Intent` in. The real implementation lives in `services::real`, the mock in `services::mock` behind `#[cfg(feature = "mock")]`. A release build carries no mock code. `examples/settings` shows the request-style profile (`src/service.rs`, `--latency`, `--fail-rate`) and `examples/dashboard` is the reference (`src/mock.rs`, `scenarios/overload.json`, `[[test]] required-features`).
2. **The mock does not touch the system.** It never opens a path outside a temporary directory it made, never starts a process, never opens a socket, never writes the user's configuration. Destructive operations change a copy in memory; the window of an agent also takes `ZELAZO_PLATFORM=memory` so that it does not replace the user's clipboard. Mark controls that delete or change a device with `Element::destructive`, so the explorer leaves them alone even in the mock.
3. **The mock is not instant.** An instant answer hides the states users meet: loading, a spinner, a slow answer, a failure, a late answer overtaking an earlier one. Give the mock services a delay profile that the command line can set, for example `--latency 300` (ms before each answer, with a spread), `--fail-rate 0.1` (a share of requests answered with an error), `--scenario FILE` (a recorded run replayed on the application clock with `Scenario` steps `at_ms` and `value`). The delays run on the application clock where the application owns the timers (`Task::after`, `Task::timer`), so a test moves time with `ui.advance(ms)` and waits for nothing; a thread that sleeps belongs only to a mock served to a real window. This profile is a convention of the application; the framework only provides `Scenario`, `Inbox` and the clock.
4. **Every state a service can be in has its own screen id**: loading, empty, filled, error, offline. The registry (`--screen <id>`) is how you show them without waiting for them to happen.
5. **Record real runs and replay them.** `--record FILE` writes what the real service said, `--scenario FILE` plays it back; a bug seen on the device becomes a scenario and then a test.
6. **A contract test** runs the same cases against the mock and the real service where the real one can run in CI, so the mock does not drift from the truth.

## 5. The `justfile`: one vocabulary for every project

Every application has a `justfile` at its root with the same recipes, so a person or an agent does not read the build system to learn them. Examples take the form of `examples/justfile` and `examples/dashboard/justfile` here.

| recipe | what it does |
|---|---|
| `just` | lists the recipes |
| `just run [args]` | the real application, debug; `--help` lists the options |
| `just run-mock [args]` | the mock application (`--features mock`), the safe one for experiments; `--scenario`, `--latency`, `--fail-rate` |
| `just runr [args]` | release |
| `just dev` | hot reload: the window restarts in the state it had whenever a source changes |
| `just shot [--screen ID]` | one picture into `tmp/` without a window (`--png`) |
| `just lint` | fmt, clippy with warnings as errors; **the only check after a change** |
| `just test [crate]` | tests; the whole suite only when asked, a single crate when a behavior change needs it |
| `just check` | lint, all tests, every screen once; before a merge |
| `just screens` | the screens of this tree against the base branch, sent to data_storer (section 7) |
| `just features` | every feature builds without a warning (`cargo hack`) |
| `just cross` / `just test-aarch64` / `just test-window` | cross builds, qemu, a real window under Xvfb; only when asked |
| `just doctor` / `just setup` | tools the repository needs, and installing them |

Keep recipes thin: a recipe that grows beyond a few lines becomes a script in `tools/` and the recipe calls it. A script for one occasion goes to `tmp/`, which is in `.gitignore`.

## 6. Code style

- Rust style from the skills `rust-style-guide` and `rust-setup`: files up to 500 lines, `unwrap` only in tests, errors with `thiserror`, no panic in the UI layer.
- **Typed, not stringly.** Parse text once into an enum (`named_enum!`, `FromStr`), never `match` on a literal in the logic. Keys and ids are constants (`const SAVE: &str = "settings-save"`) built by a function when they repeat (`row_key(i)`), shared by the view and the tests. A key is global in the window: prefix it with the screen, and never use `-row-` in a child key of a `virtual_list`.
- Widgets are functions returning `Element<Msg>`; the application's own widgets live in one crate and use tokens (`color::SURFACE`, a spacing token), never a literal color or size in a screen.
- Text that may be longer than its box has an explicit `text_overflow` (`Ellipsis`); a one-line cell is marked so, because text wraps by default.
- `view` builds only what is visible and has no side effects; a long list is a `virtual_list`; a subtree that rarely changes is in `ViewCx::memo`.
- Time is a message (`Task::after`, `Task::timer`), not `Instant::now()` in `update`; animations that run by themselves read `cx.still()`.
- Comments only for a non-obvious reason, one line. No commented-out code. Only the plain hyphen `-`, never an em or en dash, in code, comments, commit messages and docs. Documentation is one paragraph per line, not wrapped.
- Everything in the repository (code, docs, commits) is in one language agreed in its `CLAUDE.md`.

## 7. Tests and screens: how to verify a GUI

Order of work for a change in a screen, cheapest first:

1. **Logic**: a pure `state.update(msg)` test without a harness.
2. **The screen over a fake backend**: `harness(group, id, &backend)`, `click("key")`, `type_text`, `backend.take_sent()`, `ui.text("key")`. No tokio, no waiting; `ui.advance(ms)` for timers.
3. **The classes**: every registry id has no diagnostics and a name on every clickable node; `Harness::monkey` and `Harness::explore` with a check of the application's state; `sweep_poses` for hover, press, focus and disabled. These find the bugs a hand-written test does not think of, so they run for every new screen.
4. **Look at the picture**: `just shot --screen ID` and read the PNG; the loop from a change to an image takes about a second. Golden screenshots are refreshed only deliberately (`UPDATE_GOLDEN=1`) and after looking at the file.
5. **Compare with the previous version with data_storer**: `just screens`. It renders the screens of the base branch and of the working tree, uploads both and gets back a pixel comparison, a tree comparison (a node moved, a text changed), the frame numbers and the animation tapes. Run it before a merge and attach the link to the merge request. A difference with no intention behind it is a regression; an intended one is described in the commit. `data_storer` is found through `DATA_STORER` (host and port), otherwise `127.0.0.1:8787` and the docker gateway; the address is never written into the repository. When there is no server, `just compare_screens REF` leaves the same report locally in `tmp/visual/compare/`.
6. **The window on a device or under Xvfb** only when asked: `just test-window`, `just test-aarch64`.

A test that waits for real time is a test that is wrong: use the application clock. A test that touches the user's files, configuration or clipboard is wrong too: set `XDG_CONFIG_HOME` to a temporary directory and `ZELAZO_PLATFORM=memory`. Explorer and monkey runs press Delete on focused nodes, so an application that works on real files needs a guard (a path outside the test directory is refused in `cfg(test)`).

A bug is fixed with a test that fails first: reproduce it as a scenario, a screen id or a harness test, then fix.

## 8. Working with an agent

An agent drives the application through the protocol (`--stdio` or `--mcp`, `AGENTS.md`), so the application should make that cheap:

- the binary takes `zelazo_shell::cli::Common` (`--png`, `--tree`, `--stats`, `--stdio`, `--mcp`, `--control`, `--gui`) and its own options through a typed enum;
- logging goes to stderr (`tracing_subscriber::fmt().with_writer(std::io::stderr)`), because stdout carries the protocol;
- the agent works on the **mock** application unless the task is about the real service; a real window of an agent runs with `--gui --stdio`, which also chooses the memory clipboard;
- the loop is: `tree` with a filter or `find` to learn the keys, an input by key, `diff` to see the effect, `wait` instead of sleeping, a screenshot only when the look is the question.

### Rules for agents (copy into the application's `CLAUDE.md`)

- Start with `docs/DECISIONS.md` and this file of zelazo; the application's own screens, keys and ids are in the registry and `tokens.rs`.
- After every change run `just lint` and nothing more. Run a single crate's tests when behavior changed; the full suite, `just check`, cross builds and window tests only when the user asks.
- Run and try the application with `just run-mock`, never the real one, unless the task is about the real service.
- A new screen state gets a registry id, a test over the fake backend, and a pass of the explorer. A new widget state gets a screen for it.
- Keys, ids and options are constants and enums; no `match` on a string literal.
- A problem in an external dependency or tool goes into `TO_REPORT.md` immediately (project and version, where to report, what is wrong, a minimal example or the place of the workaround); never report upstream without being asked.
- Commit locally after each finished unit of work with a green `just lint`; never push or open merge requests without being asked.
- Do not hard-wrap prose, do not add comments that restate the code, use only the plain hyphen.
- Scratch files go to `tmp/`. When the user must run something, write one script there that prints labeled results and give a single command, not a sequence of commands.

## 9. Checklist for a new application

1. `cargo new`, depend on `zelazo` with the features you need (section 2), copy `[lints]`, profiles and `rustfmt` from the `rust-setup` skill.
2. Write the `justfile` of section 5 and the `CLAUDE.md` of section 8.
3. Write the model and the service traits first, with the mock and its delay profile; then the first screen over the fake backend, with a registry id.
4. Add `--screen`, `--png`, `--stdio` through `cli::Common`; make `just shot` work.
5. Add the tests of section 7, point `just screens` at the registry (`tools/visual/screens.json` shows the format) and run it once to have a baseline in data_storer.
6. Only now add screens. Each one: id, test, explorer, comparison.
