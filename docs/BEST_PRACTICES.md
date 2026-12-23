# Best practices: how to build an application on zelazo

The recommended way of building an application, for people and for agents writing code in it. It does not repeat the details of the neighbours: `DEBUGGING.md` has the switches and the comparison tooling. Sections 9 and 10 hold the application structure and the day to day practice. This file says what to choose and in which order, so that every application ends up looking the same and an agent that has never seen it knows where things are. Copy the "Rules for agents" section into the `CLAUDE.md` of the application.

## 1. Principles

A list of short points; an application that wants to track them copies it into its own `CLAUDE.md` or `docs/` and marks what is done. One line each; the link after it says how, and where to look at a working implementation.

### The reference application

Every point below that says "see" points at real code in one place, so that a person or an agent can open it and copy the shape: **[`examples/settings`](../examples/settings)**, a small application that has every layer of the list (a service trait with a mock profile, a typed `Msg` and `update`, a screen registry, translations, a `justfile`, and tests of every kind). Run it with `just examples/run settings`, a screen of it with `just examples/run settings --screen <id> --png tmp/out.png`.

| What | Where in `examples/settings` |
| --- | --- |
| state, `Msg`, `update`, `view` | [`src/app.rs`](../examples/settings/src/app.rs) |
| the service behind a type, with latency and failures | [`src/service.rs`](../examples/settings/src/service.rs) (`--latency`, `--fail-rate`) |
| screen registry, every state with an id | [`src/screens.rs`](../examples/settings/src/screens.rs) |
| command line through `cli::Common` | [`src/cli.rs`](../examples/settings/src/cli.rs) |
| translations, ids as generated constants | [`src/tr.rs`](../examples/settings/src/tr.rs), [`locales/`](../examples/settings/locales), [`build.rs`](../examples/settings/build.rs) |
| interaction, golden, locale and mock-profile tests | [`tests/settings.rs`](../examples/settings/tests/settings.rs) |
| explorer and monkey runs | [`tests/explore.rs`](../examples/settings/tests/explore.rs), [`tests/monkey.rs`](../examples/settings/tests/monkey.rs) |
| real-window and GPU checks | [`tests/gpu.rs`](../examples/settings/tests/gpu.rs), [`tests/gl.rs`](../examples/settings/tests/gl.rs) |
| the control protocol server | [`tests/serve.rs`](../examples/settings/tests/serve.rs) |
| `justfile` | [`justfile`](../examples/settings/justfile) |

What `settings` does not show has a second reference: `examples/dashboard` (a mock backend with a scenario file), `examples/log_viewer` and `examples/file_table` (virtualized lists over many rows), `examples/benchmarks` (`ViewCx::memo`), `examples/decoder_pool` and `examples/camera_wall` (many video streams). The full list is `just examples/list`.

### Architecture

- The view is a function of the state: a click is a message, only `update` changes anything, no state hides in widgets or statics. See `Msg` and `update` in [`app.rs`](../examples/settings/src/app.rs); [section 10](#10-day-to-day-state-messages-view-input), "The model: state, message, view".
- The real world (services, disk, network, system) is behind a trait; the GUI reads a snapshot and sends intents. See [`service.rs`](../examples/settings/src/service.rs) and [section 9](#9-application-structure-many-crates-logic-separate-from-the-gui), "The seam: snapshot and intents".
- Logic lives in crates without the GUI; the GUI crate only maps snapshots to views and events to intents. See [section 9](#9-application-structure-many-crates-logic-separate-from-the-gui), "Layers".
- Strong types instead of magic values: enums for every state, mode, tool, column and choice; no strings or integers that stand for a variant, no `match` on a string literal. See `Page` and `Msg` in [`app.rs`](../examples/settings/src/app.rs) and the `Flag` enum in [`cli.rs`](../examples/settings/src/cli.rs); [section 6](#6-code-style).
- Keys, ids, names and settings keys are constants, not repeated literals; numbers with a meaning have a named constant. See [section 6](#6-code-style), "Typed, not stringly", and [`DECISIONS.md`](DECISIONS.md).
- Errors are values shown to the user (a message, a diagnostic), not `unwrap` or a panic; `unwrap` only in tests. See `CliError` in [`cli.rs`](../examples/settings/src/cli.rs) and the failing save in [`tests/settings.rs`](../examples/settings/tests/settings.rs) (`a_failing_save_shows_the_error_and_a_retry_may_succeed`).
- Every text the user sees goes through the translation layer; no hard-coded UI strings. See [`tr.rs`](../examples/settings/src/tr.rs) and [`locales/`](../examples/settings/locales), where the ids become Rust constants so that a misspelled id does not compile ([`build.rs`](../examples/settings/build.rs)).

### Addressability and debugging

- Every node has a stable key, a role and a name; what an agent can find, a test can find. See [`ARCHITECTURE.md`](ARCHITECTURE.md) and the stable-names test `every_screen_state_renders_cleanly_in_every_built_in_theme_under_stable_names` in [`tests/settings.rs`](../examples/settings/tests/settings.rs).
- A screen is data: every state worth looking at has an id in a registry (`--screen <id>`) and runs on placeholder data. See [`screens.rs`](../examples/settings/src/screens.rs) and [section 9](#9-application-structure-many-crates-logic-separate-from-the-gui), "The screen registry".
- The application starts with `--control`, `--screen`, `--png` and `--stdio` through `cli::Common`, and `just shot` works. See [`cli.rs`](../examples/settings/src/cli.rs), [`tests/serve.rs`](../examples/settings/tests/serve.rs) and [`PROTOCOL.md`](PROTOCOL.md).
- Problems are `Diagnostic`s, not panics; tests treat a warning as an error, `allow(Code::...)` only with a reason. See [`DEBUGGING.md`](DEBUGGING.md), section 1.
- The application can be debugged without a human: an agent can start it, read the tree and the frame numbers, click, and take a screenshot. See [`DEBUGGING.md`](DEBUGGING.md), [section 2](#2-dependencies-and-features) and the agent path in it.

### Mock and safety

- A mock version of the application exists (`--mock`): the same screens over a fake backend with a delay profile, no access to anything outside its process. See [section 4](#4-two-applications-from-one-code-real-and-mock); the request-style profile is [`service.rs`](../examples/settings/src/service.rs), the scenario-driven one is `examples/dashboard` (`src/mock.rs`, `scenarios/overload.json`).
- In the mock every button works, including delete, so a person or an agent may click everything. See [section 4](#4-two-applications-from-one-code-real-and-mock).
- The mock can produce many results (hundreds of thousands, millions) so the performance scenarios have something to scroll and sort. See `examples/file_table/src/scan.rs` and `examples/log_viewer/src/feed.rs`.

### Tests and scenarios

- Tests of different kinds exist: unit tests of the logic, harness tests of interactions, golden screenshots, tree diffs, an explorer or monkey run, a real-backend test. Each kind has a file in [`examples/settings/tests/`](../examples/settings/tests) (table above); [section 7](#7-tests-and-screens-how-to-verify-a-gui) explains how to choose.
- Scenario tests walk through the whole application like a user (every screen, tool, popup, a long list scroll, sort, select, delete) and fail on a diagnostic or a wrong result. See `exploring_from_every_registered_screen_state_finds_no_problem` in [`tests/explore.rs`](../examples/settings/tests/explore.rs) and `examples/dashboard/tests`.
- The same scenarios measure performance: every step is timed with its frame stages (`zelazo::test::StepRecorder`, `tools/perf`), the slowest steps are listed and a run can be compared with an earlier one. See [`WORKFLOW.md`](WORKFLOW.md), "Perf scenarios", and [`crates/zelazo-test/src/steps.rs`](../crates/zelazo-test/src/steps.rs).
- A new slow interaction found by a person becomes a new step of the scenario, so it stays measured. See [`WORKFLOW.md`](WORKFLOW.md), "Perf scenarios".
- Every screen is run in every theme and in the languages that matter (also the widest and the one with a different script) and its screenshot is compared. See `every_state_is_clean_in_english_and_in_the_longer_pseudo_locale` in [`tests/settings.rs`](../examples/settings/tests/settings.rs) and [`DEBUGGING.md`](DEBUGGING.md), "Two versions of the same code (`just screens`)".
- Real-window checks exist for what the harness cannot show (the window, the GPU renderer, input from the system). See [`tests/gpu.rs`](../examples/settings/tests/gpu.rs), `just test-window` and [section 7](#7-tests-and-screens-how-to-verify-a-gui).

### Presentations, films and other things an agent can produce

- A film (MP4) of the application is made from a TOML script by `--film`, which every application on `cli::Common` takes; a user asks the agent "make a film of how X works" and the agent writes the script, checks it with `--film-check` (seconds, no frame drawn), looks at chosen moments with `--film-frames` and makes the film last. The working example is [`examples/editor/films/typing.toml`](../examples/editor/films/typing.toml): `just examples/run editor --film examples/editor/films/typing.toml` writes `tmp/films/typing/typing.mp4` (needs `ffmpeg` on `PATH`). The generic actions (`caption`, `press`, `type`, `scroll`) need no code, because they drive the application by node key; an application only adds a `Production` for what a user cannot do (events of a fake service, several designs side by side). The wiring is one line in the application's `cli.rs`: `Mode::Film(request) => cli::film_plain(build, &request)` ([`examples/editor/src/cli.rs`](../examples/editor/src/cli.rs)), or `cli::film(&Films, &request)` with a `Production`. The script format, variants, `crop`, `grid` layout and the limits are in [`FILMS.md`](FILMS.md); `just films_upload` sends the films to data_storer to be played in the browser.
- Because the script addresses nodes by key, the keys of section "Addressability" are what makes a film possible: an application with stable keys needs no extra work for a presentation.
- Pictures for documentation and for a presentation come from `--screen <id> --png FILE` (any theme, locale and scale) and `--film-frames`; never a hand-made screenshot of a window.
- Motion can be inspected without a video: `--poses` and `--tape` (`TapeRequest`, see the usage text of [`examples/settings/src/cli.rs`](../examples/settings/src/cli.rs)) write the frames of an animation or a scripted session.
- End-to-end scenarios as data: a JSON file of protocol calls with expected answers, run in parallel with `just e2e` ([`tools/e2e/scenarios`](../tools/e2e/scenarios), for example `settings_screens.json`); this is the cheapest way to give an agent a regression check that is not Rust.
- Screens compared between two versions of the code and shown side by side in the browser: `just screens` ([`DEBUGGING.md`](DEBUGGING.md), "Two versions of the same code").
- Hot reload while an agent edits: `just examples/dev <name>` rebuilds and restarts the window in the state it had.
- A new application gets all of the above by taking `cli::Common` and writing a `justfile` with `run`, `shot` and a film recipe (section 5); an agent should be told about them in the application's `CLAUDE.md` (section 8, "Rules for agents").

### Resources and build

- Idle draws nothing: no timers or polling that repaint a static screen (0 frames when nothing changes). See [`DEBUGGING.md`](DEBUGGING.md) (frame numbers) and [`DECISIONS.md`](DECISIONS.md).
- Long lists and tables are virtualized and subtrees that do not change are memoized (`ViewCx::memo`). See `examples/log_viewer/src/lib.rs`, `examples/file_table`, `examples/benchmarks/src/cases.rs` and [section 10](#10-day-to-day-state-messages-view-input).
- Heavy work (scans, decoding, I/O) runs off the UI thread and reports progress as messages. See `Task::run` and `Task::after` in [`app.rs`](../examples/settings/src/app.rs), `examples/file_table/src/scan.rs` and `examples/decoder_pool/src/decoder.rs`.
- Only the features the application uses are enabled and `just lint` is the single check after a change. See [section 2](#2-dependencies-and-features) and [`Cargo.toml`](../examples/settings/Cargo.toml).
- The `justfile` has the common vocabulary (`lint`, `test`, `fix`, `run`, `shot`) and long recipes write their duration to a log. See [section 5](#5-the-justfile-one-vocabulary-for-every-project) and [`justfile`](../examples/settings/justfile).
- The application runs and is tested on the weakest target it promises. See [section 10](#10-day-to-day-state-messages-view-input), "On a weak device".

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

A small application is one crate with `impl App` (`examples/editor`). Once screens or people multiply, split it as `BEST_PRACTICES.md` says:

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
- `view` builds only what is visible and has no side effects; a long list is a `virtual_list` (rows of different heights: `.row_heights(&RowHeights::new(..))`, built once and kept in the state); a subtree that rarely changes is in `ViewCx::memo`.
- An update that changes nothing the view reads returns `Task::keep_view()`: a list's `on_visible` handler that only queues thumbnails for the rows in view, a timer that found nothing to do. The view is then not built again for it (once per scroll step instead of twice); after input it is built as always. The harness builds it anyway and fails the test with `W-APP-007` when it came out different.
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

7. **A full scenario with the numbers** (`StepRecorder`, `tools/perf`, `docs/WORKFLOW.md` "Perf scenarios"): every application has an automatic walk through all its screens on the mock with large data (`just perf`, and `just perf-window` for the real window), which writes the time of every step with the stages of its frame. It needs nothing from the user, so it runs in a loop of an agent or in the night, and it finds what a small list never shows (a blocking sort, a per-frame scan of a long list, a layout of a huge tree). Add a step whenever a slow interaction is found.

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
- Keep a full perf scenario (`just perf`, `examples/perf_scenarios.rs`: every screen on the mock with large data, wheel, pointer walk, clicks, menus, popups, select, sort, delete) and read its summary after a change that could touch a long list, the layout or the update loop; a slow interaction found by hand becomes a step of it.
- Keys, ids and options are constants and enums; no `match` on a string literal.
- When the user asks for a film, a presentation or pictures of a behavior, read `docs/FILMS.md`, copy `examples/editor/films/typing.toml`, write the script in `films/`, check it with `--film-check`, look at it with `--film-frames`, then make it with `--film`; output goes to `tmp/films/`.
- A problem in an external dependency or tool goes into `EXTERNAL_DEPS.md` immediately (project and version, where to report, what is wrong, a minimal example or the place of the workaround); never report upstream without being asked.
- Commit locally after each finished unit of work with a green `just lint`; never push or open merge requests without being asked.
- Do not hard-wrap prose, do not add comments that restate the code, use only the plain hyphen.
- Scratch files go to `tmp/`. When the user must run something, write one script there that prints labeled results and give a single command, not a sequence of commands.

## 9. Application structure: many crates, logic separate from the GUI

A pattern written down from porting a large device application (over 150 screens, a fixed window, network services) from egui to zelazo. A small application needs none of these layers: one crate with `impl App` is enough (`examples/editor`). The following is worth introducing when screens keep growing or several people or agents work on the code at once.

### Layers

| Layer | What it contains | What it depends on |
|---|---|---|
| model, domain | data types and rules (validation, plan, permissions); no I/O | nothing from the GUI |
| services | a trait per service, `Snapshot` (immutable state seen by the GUI), `Intent` (a GUI request), implementations: mock and real | model |
| runtime | a thread that executes intents, publishes a new `Snapshot` and wakes the GUI | services |
| application widgets | building blocks with the application's look on zelazo primitives (`Element`, `Style`, tokens of its own theme) | zelazo |
| shell | `impl App`, navigation, bar, on-screen keyboard, command line, the screen group trait | widgets, services |
| screen groups | one crate per group: state, `Msg`, `update`, `view`; a preview binary of the group alone | shell, widgets |
| application | the binary: all groups behind the shell | groups |

The first four rows do not know zelazo. Thanks to this, the same model, services and mocks serve two GUIs at once (the egui port and the zelazo port use the same crates through `path`), and logic tests build nothing graphical.

Mock services and the options that choose them (`--scenario`, recording) go behind the application's own cargo feature `mock`, off by default, which turns on `zelazo-app/mock` (where `zelazo_app::Scenario` lives): a release build carries none of them, its tests and mock runs ask for the feature (`cargo test --all-features`, a `run-mock` recipe). `examples/dashboard` shows it (`src/mock.rs`, `[[test]] required-features`, `just examples/dashboard/run-mock`).

### The seam: snapshot and intents

A screen never calls a service. It reads an `Arc<Snapshot>` (cheap, on every view build) and sends an `Intent`; nothing blocks and nothing waits. The runtime executes the call on its own thread, publishes a new snapshot and wakes the window:

```rust
let inbox = zelazo_app::Inbox::new();
let published = inbox.clone();
let backend = runtime::start(&config, Arc::new(move || published.send(Msg::Backend)));
// ...
run_app(shell, options, |harness| Server::new(harness.listen(&inbox)))
```

`App::init` returns the task that runs once at start (open the file given on the command line); it is not run when a log is replayed.

`Inbox` is for what has no end (successive service states, bus events); a single query with a result is `Task::run`. A message from `Inbox` reaches `update` like any other and is in the log, so replay reproduces it. Every state a service can be in (loading, error) must have its own drawing on the screen that depends on it.

### A screen group with its own messages

A group is a type with state and its own message enum; the shell is generic over the group:

```rust
pub trait Screens: 'static {
    type Msg: Clone + Send + Sync + Debug + 'static;
    fn select(&mut self, id: &str, domain: &mut Domain) -> Option<Route>; // screen state from a registry id
    fn update(&mut self, msg: Self::Msg, env: &mut EnvMut) -> Task<Self::Msg>;
    fn backend_changed(&mut self, env: &mut EnvMut) {}
    fn view(&self, route: Route, cx: &ViewCx, env: &Env) -> Element<Self::Msg>;
    fn overlay(&self, route: Route, cx: &ViewCx, env: &Env) -> Option<Element<Self::Msg>> { None }
}
```

The application composes groups with an enum having a variant per group and maps views and tasks: `self.start.view(route, cx, env).map(Msg::Start)`, `self.start.update(msg, env).map(Msg::Start)`. A group does not know the whole application's message type, so it builds and tests on its own; its preview binary (`preview_screens_<g>`) runs the same shell with one group, so an unfinished group does not break the build for the others. `ViewCx::memo` inside a mapped part is built every frame (the previous view holds its handlers already as whole-application messages): put memo around `.map(..)`.

`Env` (for the view) is read-only, `EnvMut` (for `update`) lets you change shared domain state and ask for navigation. The view is a function of state: a click is a message, only `update` changes anything. This is the main difference from immediate mode (egui), where drawing and state change live in one function.

### The screen registry

Every screen state worth a screenshot has a fixed id (`starting_login_error`). `select(id)` sets the state, and the binary accepts `--screen <id>`; with `--png` it takes a screenshot without a window and without an X server (tens of milliseconds), with `--stdio` it exposes that state under the protocol. The same ids serve tests ("every screen without diagnostics"), random input (`Harness::monkey`) and comparing appearance between versions or implementations. Animations in such a run stand on the first frame (the application clock does not run by itself), so a screenshot is repeatable without a separate "still" mode in every widget.

### Testing a screen without services

`FakeBackend` (the application's own test helper, not part of zelazo) is a `Store` with a snapshot that the test publishes, and a list of intents the screen sent; no tokio and no waiting:

```rust
let backend = FakeBackend::default();
let mut ui = harness(group(), "starting_loaded", &backend);
ui.type_text("welcome-username", "admin").unwrap();
ui.click("welcome-login").unwrap();
assert_eq!(backend.take_sent(), [Intent::Login { .. }]);
backend.update(|snapshot| snapshot.login = Login::Rejected);
published(&mut ui); // what the runtime's waker does
assert_eq!(ui.text("welcome-login-error-text").as_deref(), Some("Incorrect data"));
assert!(ui.click("welcome-login").is_err()); // the dialog is modal: Covered
```

`ui.text(key)` says what the node shows: the text of a text node, the value of a field (`ui.text("welcome-username")` is the typed login, also in a password field), and for any other node the first text under it (a button's label). A click by key on a disabled node (`state.disabled`) or one covered by a dialog is an error (`Dispatch(Disabled)`, `Covered`), so a test does not have to check by itself whether the button could be pressed. To assert on a state without pressing, `ui.is_enabled(key)` and `ui.state(key)` (disabled, checked, selected, value) read the node as the view built it, so a test file needs no tree walking helper of its own.

### A custom look

An application with its own design (pixels from Qt, Figma) does not tune the `zelazo-widgets` widgets, but has its own widget crate on the same primitives and its own theme: a TOML with `extends = "dark"`, the design's colors as additional tokens (constants in `tokens.rs`, best generated together with the theme), `-hover` and `-pressed` variants for everything that gets pressed, one typography token per used size. A widget gets a rectangle in the parent's layout (absolute position) or leaves placement to flex; both styles can be mixed in one tree. Ready-made behaviors (text field, scrolling, focus) are taken from `zelazo-widgets` and `zelazo-behavior` with its own look (`FieldLook`), not rewritten.


## 10. Day to day: state, messages, view, input

Practices collected while porting a large touch application (over 150 screens, background services, a fixed window): what you do day to day, with the API and its pitfalls. For an agent driving the application: `DEBUGGING.md`.

### The model: state, message, view

An application is a type with `impl App`: `update(&mut self, msg) -> Task<Msg>` changes the state, `view(&self, cx) -> Element<Msg>` builds the tree from the state alone. Three rules whose violation cost the most during the port:

1. **The view changes nothing.** In immediate-mode toolkits (egui) the code that draws a screen updates state on the side ("another contact was chosen, so fill in the form"). Here such things happen in `update` or in reaction to new data from the backend, and `view` only reads. In practice: a function `follow_x(&mut self, ...)` called at the end of `update` and after every backend publication.
2. **A click is a message, not a return value.** A widget gets a message to send (`.on_press(Msg::Save)`) or a function that builds it (`on_select: impl Fn(usize) -> Msg`). A widget with its own small message type (form, dialog) returns `Element<FormMsg>`, and the screen maps it through `.map(Msg::Form)`; the state of such a widget has `update(msg) -> Option<Event>`, which tells the screen what to do (save, cancel).
3. **Time arrives as a message.** A delay is `Task::after(500 ms, Msg::Due(number))` with a change number so that only the last one counts (debounce), or a named `Task::timer("snackbar", 4 s, Msg::Hide)` that a later update pauses, resumes or cancels by its name (`Task::pause_timer`, `resume_timer`, `cancel_timer`; a paused timer keeps the time it had left, and setting a name again starts it over; a snackbar with `.on_hover(Msg::Hovered)` pauses it while the pointer is over it); a test moves the clock (`ui.advance(500)`) and checks the effect without waiting. `Instant::now()` in `update` is acceptable only where the test does not touch it (e.g. a double tap on the keyboard's Shift). A spinner is the exception: a `Polyline` with `.spinning(Spin::new(turn_ms, steps))` turns about the center of its node's box on the window's clock without a message or a view built again (the steps set the frame rate), so an indeterminate busy indicator costs a frame of the renderer only; build its pieces at the start of a turn and give them all the same spin. What else moves by itself (a pulsing bar, a clock on screen, a timer that animates a value) reads `cx.still()` and shows its first frame when it is true: pictures (`--png`), a window opened with `--still` or `ZELAZO_STILL=1`, `window {"still": true}` and `Harness::still()` set it, and spinning lines stand then without asking.

### Data from outside

Services run on their own threads and publish a snapshot of state; the application receives one message "the backend published something" through `Inbox` (`Harness::listen`, the window wakes up by itself; the runtime has one of its own, `harness.runtime().inbox().clone()` in the `prepare` closure of `run_app`). Work that reports many times and then ends (progress, batches of results) is `Task::stream(|sender| { sender.send(Msg::Progress(n)); Msg::Done })`. `update` then copies the snapshot into the model that the screens read, and gives each group of screens a chance to react (`backend_changed`). It is worth making the same call right after entering a screen, so that it sees the current state without waiting for the next publication.

A request and a response are joined by a counter: the screen remembers a "ticket" (the value of the response counter at the moment of sending) and on every publication checks whether the response is already there. This makes the test synchronous: click, read the sent intent, publish the response, assert.

A screenshot (`--png`) has to wait until the services answer what the screen asked for during setup: a loop "pump messages while the backend has requests in flight" with a time limit, before `cli::picture`.

### Video from an external decoder

zelazo decodes nothing: codecs, containers and network streams are the application's (or a library's), and the framework takes their output with as few copies as the platform allows. A decoder thread holds a `FrameSource` (`Videos::source(name)`) and pushes `VideoFrame`s; the view shows the stream with `Element::video(key, name)`, and a new frame repaints only its tile, without building the view. `examples/decoder_pool` is the whole loop with a stand-in decoder (`just examples/run decoder_pool`, `--ram`, `--bench 60`), `examples/camera_wall` plugs in a real MJPEG decoder.

Such glue lives outside zelazo, in an application's own crate: a `Screen` that pushes CPU frames by `from_planes` over the decoder's shared bytes, hardware NV12 frames as DMA-BUF when `RenderDevice::imports_dma_buf` (on macOS VideoToolbox's IOSurface planes as Metal textures of the window's `WgpuDevice`, in `WgpuPlanes`), and decodes only while `showing` is wanted, once per taken frame (`wait_while_unseen`) and at the DCT scale covering the picture as drawn (it reads `showing` after the wait, when the window has told the size of the frame it took). A 4K camera at 30 fps contained in a 960x640 window under Xvfb on the CPU renderer: 38% of a core for the whole process at 11.6 ms p50 from push to the window taking the frame, against 302% and 17 ms decoding whole frames. The same glue turns or mirrors a camera through `VideoFrame::with_orientation` (the DCT scale is chosen for the turned picture; a turn pushes the frame on screen again through `FrameSource::latest`) and reports through `FrameSource::report` (decoder, frames decoded, dropped and failed, decode time).

- Frames in RAM: `VideoFrame::from_planes(format, size, buffer, &layouts)` shows planes where the decoder put them: any offset and stride per plane (padded rows, planes in reverse order or separate allocations of one block), Gray8, NV12, NV16, I420, I422, I444 or RGBA, `with_matrix` for BT.601/BT.709 in full or limited range. `buffer` is an `Arc<dyn FrameBuffer>`, anything that gives `&[u8]`; zelazo never copies it and holds it only while a frame shows it (renderers remember uploaded frames weakly), so a buffer whose `Drop` puts it back in the decoder's pool is reused as soon as a newer frame is drawn. `zelazo_video::Pool` is such a pool (`Pooled<Vec<u8>>` is a `FrameBuffer`; any `T`, texture sets too): `decoder_pool` and the MJPEG decoder of `camera_wall` make 2 buffers per stream for any number of frames.
- Frames in GPU memory: `VideoFrame::from_surface(format, size, Arc<dyn GpuSurface>)`. A surface offers `dma_buf()` (planes as DMA-BUF descriptors, offsets, pitches and a modifier), which the OpenGL renderer imports through EGL and the wgpu renderer through Vulkan where the driver can, and `native()`, which the wgpu renderer takes when it is a `zelazo_gpu::WgpuPlanes` (`R8Unorm`/`Rg8Unorm` plane textures made on the window's device) and the OpenGL renderer when it is a `zelazo_gpu::gl::GlPlanes`: a closure the render thread calls with the window's context current, which makes one texture per plane however the platform allows (a vendor's mapping of decoder memory such as Vivante's `glTexDirectVIVMap`, EGL images with attributes of its own) and hands them to the renderer, which deletes them when the stream's next frame comes (`crates/zelazo-gpu/tests/gl/native.rs` is a surface of this kind); all of them convert with the same shader as uploaded planes, so a hardware frame looks exactly like a software one. `download()` gives the picture in RAM for the CPU renderer, screenshots and renderers that cannot import it, at most once per frame. The surface is dropped once no renderer needs it, which is where the decoder takes it back.
- Which GPU: once a window's painter is made, `Videos::render_device()` says what draws: a description, the DRM render node (`/dev/dri/renderD128`, to open the decoder on the same GPU), whether DMA-BUF frames are imported, and `native::<WgpuDevice>()` with the device and queue to make textures on (wgpu) or `native::<GlDevice>()` with the OpenGL level (glow). The startup report prints it (`video from decoders: ...`), `stats.window.imported_frames` counts frames drawn from a decoder's GPU memory, and `stats.videos` gives every stream's published and skipped frames and where its shown frame lies (`ram`, `dma_buf`, `renderer_textures`, `download_only`).
- What to decode: after every frame it builds, the window tells the hub where each stream is on screen. `FrameSource::showing()` (or `Videos::showing(source)`) is `Showing::Unknown` until a window has drawn, `Hidden` when no part of the stream is on screen (not in the view, scrolled away, clipped, a tab not shown, the window minimized or covered whole as the system reports it, on X11 minimized as the window manager marks it, `HarnessCore::set_occluded` in tests) and `Visible { width, height }` with the size its picture is drawn at in physical pixels (the box with `MediaFit::Fill` and before the first frame, the fitted picture with `Contain` or `Cover`; its largest when shown more than once, whole even when partly clipped, so a stream in a `zoom_view` zoomed in twice is decoded at twice its box). A decoder skips decoding while `!showing.wanted()` and blocks in `FrameSource::wait_while_hidden(timeout)` until the window shows the stream again, so the application does not tell its decoders which tiles are visible; the box size lets it decode at a lower resolution or scale on its own hardware for a small tile. `decoder_pool` and `camera_wall` do both. Every window of the application is its own `Viewer` of the hub (`Videos::viewer`; the shell and the harness make one per window): each takes the frames it has not drawn and tells where it shows the streams, and a decoder hears them together, the largest size any window draws a stream at, `Hidden` only when every window that drew hides it (a camera in a small tile of the main window and full size in a pop-out is decoded for the pop-out, and minimizing one window leaves the other's wish); a closed window's viewer is dropped and wants nothing. `FrameSource::unseen()` says a window that shows the stream has not taken its last frame yet (with no window at all, nobody has), so a frame published now would replace it unseen (`stats.videos.replaced_unseen`); a source whose frames stand alone (MJPEG, a camera that can drop frames) skips decoding then: `camera_wall` drops such JPEGs undecoded (`--decode-all` turns that off), and with 9 cameras at 1080p 30 fps under Xvfb its camera threads went 292% -> 108% of a core on wgpu/llvmpipe (the window took 80 -> 104 frames a second) and 280% -> 197% on the CPU renderer. Instead of dropping, such a source can block in `FrameSource::wait_while_unseen(timeout)` until the window takes the frame and then decode its newest input: one decode per frame the window draws, never one thrown away, with the input that came last. `FrameSource::render_device()` says what the window draws with, for a decoder choosing its GPU; a decoder made before the window opens blocks in `wait_render_device(timeout)` until the window has its renderer (a test harness tells the CPU reference renderer at its first `frame()`). `FrameSource::presented()` is the sequence of the stream's last frame a window put on screen and the `Instant` its presentation returned (a harness counts a rendered `frame()`; a frame taken while its stream is hidden never counts), and `wait_presented(sequence, timeout)` blocks until that frame or a later one is presented, so a producer measures push-to-screen latency from the sequence `push` returned without polling; `stats.videos.presented` counts them. `FrameSource::latest()` is the frame the stream shows now, so a producer can push it again changed (turned with `with_orientation`, another matrix) when the picture is turned and no new frame comes. A producer asked to decode its last input again for a picture the application is about to draw larger (a stopped camera zoomed in) blocks in `FrameSource::wait_while_showing(shown, timeout)` until the window draws the stream otherwise than `shown`, the size it read when asked, so it decodes at the new size rather than the old one the window still reports until its next frame. A decoder of inter-coded video (H.264, HEVC) has to decode every frame and cannot skip this way. The box size pays too: `camera_wall` decodes at 1/2, 1/4 or 1/8 of the size inside the JPEG's DCT where that still covers the tile (`MjpegDecoder::set_at_least`, `--full-frames` turns it off); 9 cameras at 1080p in 411x212 tiles get 480x270 frames, and under Xvfb (wgpu/llvmpipe) the window showed all 270 frames a second at 94% of a core in the camera threads against 112 frames at 89% with whole frames (about 3.5 against 8 ms of CPU a frame, Huffman decoding is not scaled; 16 times fewer bytes to upload). A frame larger than its box is drawn from a level (the mean of each block, so it does not alias) on every renderer, but it is still uploaded whole and every pixel is read once a frame: decoding at the box size spares both. `decoder_pool` stands in for a decoder with a hardware scaler: its streams come out at the size of their box (`--full-size` turns it off); 4 streams of 1080p in 620x322 tiles under Xvfb (wgpu/llvmpipe, `--ram`) uploaded 36 instead of 373 MB a second at 241% instead of 821% of a core for the whole process, the same 120 frames a second shown.
- What the decoder did: `FrameSource::report(ProducerReport { name, received, made, skipped, failed, frame_time, last_error })` keeps the producer's own counters beside the stream, and `stats` shows them as `videos.<source>.producer` (also for a stream that has no frame yet, such as a decoder that fails every input), so whoever looks into a slow or blank video sees the decoder's side without the application's logs. Cheap enough to call after every frame.
- Drawing of the application's own on the GPU (a 3D view, a shader effect, a chart drawn by another library) goes through the same door as an RGBA frame: on wgpu the application renders into an `Rgba8Unorm` texture (premultiplied alpha, `COPY_SRC`) on the `WgpuDevice` and pushes it as `WgpuPlanes`; on OpenGL the `GlPlanes` closure may draw into a texture through a framebuffer of its own, and what it leaves bound (framebuffer, program, vertex array, buffers, attributes, pixel store) is put back and its OpenGL errors dropped before the renderer goes on. Either way one GPU copy of the picture per frame, and `download()` is what the CPU renderer and screenshots show.
- A camera mounted on its side or a front camera's mirror image: `VideoFrame::with_orientation(Orientation { rotation: Rotation::Clockwise90, mirrored: true })` (the eight EXIF orientations; mirrored left to right first, then turned). The frame is laid out and fitted at `displayed_size()`, and the renderers read every shown pixel from where it is stored: the YUV pass of both GPU renderers does it as it converts (also for `WgpuPlanes`, `GlPlanes` and DMA-BUF planes), so turning costs no copy there; the CPU renderer and screenshots convert, then turn (one more copy), and an RGBA frame from RAM, or a turned RGBA `WgpuPlanes` texture, is turned on the CPU for the GPU too.

Copies of a frame on its way to the screen (the decoder writing its output not counted):

| Path | Window on wgpu | Window on OpenGL (glow) | CPU renderer, screenshots |
|---|---|---|---|
| `from_planes`, YUV | 1 CPU copy into wgpu's staging memory, then 1 GPU copy into the plane textures; rows trimmed of padding by the copy, conversion on the GPU | 1 copy by the driver (`glTexSubImage2D` with `GL_UNPACK_ROW_LENGTH`, no packing on the CPU); OpenGL ES 2.0 packs padded rows first, 1 more | 1 conversion to RGBA per frame, then the scaled draw |
| `from_planes`, RGBA | 1 copy as above; padded rows are packed first and a frame with alpha is premultiplied first, 1 more each | as on wgpu, the last copy by the driver | padded rows packed once, then the scaled draw |
| `from_surface` with `WgpuPlanes` | none: the YUV pass samples the decoder's textures (RGBA: 1 GPU texture copy) | `download`, then as `from_planes` | `download`, then as `from_planes` |
| `from_surface` with a DMA-BUF | none on Vulkan with `Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF` (requested whenever the adapter has it): one `R8Unorm`/`Rg8Unorm` texture per YUV plane through wgpu-hal's `texture_from_dmabuf_fd`, converted as `WgpuPlanes` (linear buffers of every YUV format imported on Intel's ANV, tested with udmabuf, and VA-API's Y-tiled NV12 decoder surfaces (`I915_FORMAT_MOD_Y_TILED`), every frame imported; lavapipe lacks `VK_EXT_image_drm_format_modifier`); RGBA and elsewhere `download`, then as `from_planes` | none: EGL images of the planes (OpenGL ES 2.0 included; RGBA as one `AB24` plane); where the driver refuses planes, the whole frame as one external image the driver converts (within 2 levels of zelazo's conversion on Mesa at even sizes; `ZELAZO_DMABUF=whole` tries that way first) | `download`, then as `from_planes` |
| `from_surface` with `GlPlanes` | `download`, then as `from_planes` | none: the YUV pass samples the application's textures (RGBA: 1 GPU pass) | `download`, then as `from_planes` |

Measured with `decoder_pool --bench 60` on llvmpipe (where the GPU is the CPU, so times say little and bytes say what moves): 4 streams of 1080p NV12 sent 12150 KB per frame from RAM and 0 from the decoder's textures; in a window under Xvfb for 6 s at 360p, 248 MB uploaded with `--ram` against 1.4 MB (text and quads only) with textures, 716 frames imported.

### Pixel-exact layout and flexible layout

A design in pixels (a port from another toolkit, a fixed-size panel) is built from nodes with an absolute position: a small function `at(rect)` makes a `LayoutStyle` with `Position::Absolute`, and each widget gets a rectangle in its parent's coordinates. Lists and everything that is to scroll are plain flex (`direction: Column`, `gap`, `overflow_y: Scroll`) with rows of fixed height, in which the content again stands absolutely. A long list is a `virtual_list` (only the rows in view are nodes): it fills its parent, so give it a parent of the list's size (the absolute rectangle) or a flex column where it takes the rest of the room; `.height(px)` fixes its height instead; `.on_visible(|rows| Msg)` on the built list tells which rows are in view (load thumbnails for those only). A wall of thumbnails is `virtual_grid` (cells of a minimum width and a fixed height, `scroll_to_item`, `GridSelection` for the arrow keys). `code_editor` sizes itself the same way. The scrollbars of a theme look the same everywhere: an application whose design has its own (another color, thickness or a bar flush with the edge) sets `color.scroll_bar`, `space.scroll_bar` and `space.scroll_bar_margin` in its theme file; `color.scroll_bar_idle` is the thumb while the pointer is not over the node (fully transparent: a bar that shows only on hover); `space.scroll_bar_hover` is its thickness while the pointer is over the node (a bar that widens when approached). A strip without a scrollbar (a timeline with its own arrows at the ends) is `Overflow::ScrollHidden`; an arrow sends a message, and the view asks for a position through `scroll_to_point(number, x, y)` and reads the current one from `cx.scroll(key)` (before the request is applied, that is when `cx.is_new_scroll_request(key, number)`, the position from the request counts).

- Control sizes come from the theme too: a touch theme sets `control_height = 48` (and `control_padding_y`, `mark`, `switch_width`, `switch_height`, `switch_thumb`, the table's `table_row` and `table_header`, the tree's `tree_row` and `tree_indent`) in its `[space]` table, and a custom control reads them with `cx.controls()`. One table or tree takes its own height with `.row_height(px)` (and `.header_height`, `.indent`).
- Colors are theme tokens, never values; the pressed and hover state are the `-pressed` and `-hover` variants of a token in the theme (the framework swaps them itself for a node that listens to events). Everything inside a node with `State::disabled` takes the `-disabled` variants (`on_surface-disabled` mutes its text, `accent-disabled` greys a primary button, `surface-disabled` and `border-disabled` the box of a field), everything inside a `State::selected` one the `-selected` variants (`surface-selected` fills a selected row), and a selected node under the pointer `surface-selected-hover`; a widget writes its normal tokens and sets the state, and a variant the theme lacks leaves the color as it is. A node that only paints a control (the box of a checkbox, the track of a switch, the thumb of a slider) hears nothing itself: `Style::part()` on it makes it take those variants together with the nearest node above it that listens, and none while that one is disabled. A control with no fill of its own (a ghost button) fills with `color.ghost`, transparent at rest in the bundled themes with a veil as its `-hover` and `-pressed`; a theme without that token leaves it bare.
- Typography is a token per size. The line height decides the vertical position of text: single-line and wrapped text usually have a different line height in the original, so two tokens per size are needed. An italic style is a token of its own with `italic = true`; a family without an italic face is slanted as Chrome slants it.
- Text is clipped to its box. If the original let a line stick out (a box lower than the line), the box has to be enlarged to the line height around the same center.
- Widths computed from text (`cx.caret_offsets`) are rounded up to whole pixels; a fraction gives an overflow diagnostic by one pixel.
- A label in a box shorter or narrower than its line, as Qt and egui paint one (a port that keeps the other toolkit's boxes): `Style::text_overflow(TextOverflow::Visible)` draws the one line whole past the box, placed by its alignment, and the box keeps its size with no `W-LAYOUT-003`.
- A baseline that has to land on another toolkit's pixel row: move the glyphs with `Style::text_shift(px)` and keep the box. Narrowing the box from the top instead (with a clip, to keep the overflow diagnostic quiet) cuts the lowest rows of a text that fills it.
- Glyph weight against another toolkit: compare the ink of the same text (per-pixel alpha of a crop over a plain ground), not the look. zelazo hints glyphs and, in a dark theme, lifts the edges by `2c - c^2` as egui does; a design matched to a toolkit that does neither sets `text_hinting = "off"` and `text_coverage = "linear"` in its theme file, and one whose light text lies between the two curves (Chrome on a dark ground, about halfway) sets `text_coverage = { lifted = 50 }` and tunes the percent against the reference. A design matched to Chrome on Linux also sets `text_advances = "pixel"`: glyph advances and kerning rounded to whole pixels, so words end where Chrome ends them, and `text_position = "whole"`, so a text box at a fraction of a pixel draws its glyphs from the nearest whole one as Chrome does.
- Part of a text in another color (a highlighted match, the selected letters of a field as egui and Qt paint them): `Style::text_color(range, token)` on the text node, the range in bytes of its text. Only the color changes, so it costs no layout; the field widgets do it for their selection with `FieldLook::selected_text` (`color.text_selected`), so a design only sets that token.
- A link or a struck out price: `Style::text_decoration(TextDecoration::UNDERLINE)` (or `LINE_THROUGH`, or both fields set) on the text node draws the line in the text's color across each of its lines, where Chrome puts it (the font's underline, a line-through two thirds of the ascent down); a line that has to differ from that (another color, an offset) is still a node of its own.
- SVG icons are drawn at the size at which they are shown (`SvgSource::new(name, w, h)`), tinted with the node's color or in their own colors.
- A box at a picture's shape (a camera tile of 16:9 in a column of any width, a thumbnail of a fixed height): `LayoutStyle::aspect_ratio: Some(width / height)` with one side given (a size or a percent) and the other `Auto` lays the other side out from it (CSS `aspect-ratio`; not positive means none). A video in it with `MediaFit::Fill` covers the box exactly, with no bars, so whatever is laid over the box lies over the picture, also inside a `zoom_view`: a mark, a crosshair or a region of interest is a `Polyline::in_box()` (points as fractions of its node's box) in an absolute node with all four insets 0, and it stays on the same spot of the picture at any size and zoom without the view knowing the box's size. When the box is not of the picture's shape (a tile that letterboxes a camera with `Contain`, or crops it with `Cover`), `picture_box(cx, key, cx.picture_size("camera"), fit, children)` fills its parent and puts the children in an inner box `{key}-picture` exactly where the fit draws the picture (from the box's laid out size, read through `ViewCx::size`); a video in it with `Fill` and the marks over it then agree. `ViewCx::picture_size(source)` is the shown size of the stream's newest frame (turned by its orientation), and a view that reads it is built again only when that size changes (the first frame, a decoder that scales, a turn), not for every frame.
- An image that appears during work (a photo from disk, a report page from a service) goes into `SharedAssets`: one clone goes to the window or harness (`icons.or(shared.clone())`), the other stays in the application state. A background task decodes the file (`Rgba8Image::from_png`), calls `shared.replace("page-7", image)` and sends the returned source back in a message; the view draws `Element::image(key, source)`. The source changes with every replacement (`page-7`, `page-7#2`), because the frame is incremental: an image under the same name would not be drawn again. The size to fit a box is given by `shared.size(name)`.

### Input: focus, on-screen keyboard, touch

- A `text_input` is at least `width_chars` (20 by default) characters wide, measured with its typography, whether empty or typed into, so a field in a row is no sliver and does not grow with its first letters; a column still stretches it. Give a narrower or wider field `.width_chars(n)`; a field sized in pixels (the spin box) sets `size.width` and clears `min_size.width`.
- The on-screen keyboard is ordinary application nodes with `keeps_focus()`: a press does not take focus from the field. `update` turns a key into `Task::type_text`, `Task::press_key` or `Task::blur`, and the field receives text the same way as from a real keyboard (editing at the caret, `on_input`). The view asks `cx.focused()` whether to show the keyboard and which one (`input_mode` of the field), and whether to start with Shift on (`capital`: the field has `Element::capitalize(Capitalize::Sentences)` and the text before the caret is empty or ends a sentence with `. `, `! ` or `? `, as Qt Virtual Keyboard does without `ImhNoAutoUppercase`). `capital` follows typing in the same frame: a build whose focused field changed its text is built once more.
- A dialog with a field that is to accept text at once (PIN, search): the `update` that opens the dialog returns `Task::focus("field-key")`. Focus goes to a view node built already after that update, so the field does not have to exist at the moment of the click. A key the new view does not have is the warning `W-APP-006`, which fails a harness test.
- A picture of the application's own window (a "print screen" button, a blurred copy of the screen as a privacy cover): the `update` returns `Task::window_picture(Msg::Printed)` and gets a `WindowPicture` (width, height, RGBA bytes behind an `Arc`) of the frame drawn after that update, so whatever the update closed is not in it. It is the frame of the reference renderer, whatever paints the window; encode or blur it in a `Task::run`, not in `update`. In a test the message has arrived when the call that caused it returns.
- The keyboard state (shift, symbols page) belongs to the application and resets "for a new field": the key message carries the key of the field for which the keyboard was drawn, so `update` knows when the field changed, and `view` draws a fresh state for a field in which nothing has been typed yet.
- Field rules (number range, length, allowed values) are applied by `update`: an edit that breaks a rule does not change the state, so the field shows what it had.
- A menu opened by a button: the button and the menu should be one node with `on_press_outside`. Otherwise a press of the button is a "press outside the menu" (closes), and right after it a click of the button (opens again).
- A card that closes on a press outside it (`on_press_outside`) and holds a text field can be typed into with the application's on-screen keyboard: a press on a `keeps_focus` key counts as inside the node that holds the focused field. Do not hang the closing press on a full-window backdrop under the card instead: a press reaches every node under the point, so a press on the card itself would reach the backdrop too.
- Hold: `.on_hold(|hold| ...)` gets `Hold::Started` after 500 ms (`.on_hold_after(800, ..)` for a node whose hold starts later, e.g. a tumbler wheel that opens after 0.8 s, so a release before that is still a click), `Hold::Repeat(n)` (a key that repeats) and `Hold::Released`; the function returns `None` for phases the node does not care about. After a hold has started, a release is no longer a click.
- A shortcut that works whatever has focus (Print Screen, Ctrl+S, F1): `.on_shortcut(|key, modifiers| ..)` on the root of the view (or on a dialog, which is asked before the root because it comes later in the tree). It hears every key before the focused node does, so return `None` for everything that is not a shortcut, plain characters above all. While a `Layer::Modal` node is open (a `dialog`), the shortcuts of everything before it in the tree, the root among them, are not heard (Slint stops keys at a popup): a shortcut the dialog needs, it declares itself.
- An action that runs while a key is held (a jog with the arrow keys): `.on_key_up(|key, modifiers| ..)` on the node that gets the press (its `on_key`, the focused node or the node whose `on_shortcut` took it) hears the release, even when the focus moved in between; nothing else does, shortcuts never. In tests `Harness::release_key`, in the protocol the input `key_up`.
- Momentary control (moves while held, a jog arrow): `.on_pointer_down(|_| Start)` with `.on_pointer_up(Stop)`; the release is told wherever the pointer is and also when the press is lost (pointer left the window, the finger began to scroll), so the motor never keeps running.
- Touch: in a window every finger scrolls what is under it (`Harness::drag_scrolls` enables the same for the mouse, which is convenient when working on a device application at the desk). Movement below 10 units is still a click.
- Kinetic scrolling (a device list, a photo strip): `.drag_scrolls(None)` on the scrolling node makes the mouse drag it too, and a release at speed glides on, slowing down at 1500 units/s^2 (Qt `Flickable`); `drag_scrolls(Some(row))` comes to rest on a row. The glide runs on the application's clock, so `ui.flick(from, to, ms)` followed by `ui.advance(..)` is deterministic, and the window wakes only while it moves. A press that moved by more than 10 units clicks nothing under it, and a press on a gliding list only stops it, as does a tap in the 100 ms after the list stopped (the finger lifted or the glide ended; `zelazo_behavior::TAP_BLOCK_MS`). `Harness::advance` stops at every 16 ms frame of a glide, so the application hears each step of a sliding value. `drag_scrolls_elastic(rows)` lets a drag pull the content past an end at half the finger's speed and springs it back when let go (Qt `Flickable`'s overshoot); the scroll offset, the scroll bar and the `Scroll` events stay at the end. `drag_pages(width)` turns pages (Qt `SwipeView`): a quick release goes on to the next page edge the way it moves, never further, in at most 300 ms (`zelazo_behavior::PAGE_MS`), a slow one back to the nearest page; a row of screens as wide as the box with `overflow_x: ScrollHidden` is a pager, and the `pager` widget is one with dots and only the screens near the one shown built. Desktop lists leave it out and scroll by the wheel.
- A value moved by dragging (a tumbler wheel): `.on_slide(PanValue { value, min, max, axis, unit, whole, elastic, max_speed }, Msg::Slid)` - the application keeps the value, `Slide { value, settled }` arrives on every step of the drag and of the glide after it, and `settled` once at the end (on a whole number with `whole`). A negative `unit` grows the value when the finger goes up, as a wheel whose next row is below. With `elastic` a drag past `min`/`max` moves at half the finger's speed and the release springs back to the end, so the value the application hears may lie outside the range while the finger is down (keep it, clamp only what is current); `max_speed` (units of layout per second) caps how far a flick carries. A tap stays a press and a long press a hold, so the same node can open something on hold.
- A box scrolls only along an axis whose overflow is `Scroll` or `ScrollHidden` (`NodeLayout::scroll_range`): content wider than a box that clips it (`Overflow::Clip`), or wider than a list that scrolls up and down, never moves under a drag, a flick or the wheel, also on a touch screen where every drag scrolls.
- The keyboard itself goes into `Layer::Keyboard` (an absolute node at the bottom of the root, `.layer(Layer::Keyboard)`): it is drawn above dialogs and takes the presses on its whole box, it is no focus scope (Tab and keys stay with the dialog), and a press on it is outside nothing, so a dialog that closes on `on_press_outside` stays open while its field is typed into. Like Qt's `InputPanel`.
- The page pans up for the keyboard (Android `adjustPan`) when its node calls `.pans_for_keyboard(cx)` after its `layout`: after each layout the framework works out how far the focused node reaches under the topmost node of `Layer::Keyboard` and moves that page up by as much and 8 px more, painting and pointer alike (`ViewCx::keyboard_pan`); a field above the keyboard, or no keyboard, gives 0. Put it on the page that holds the fields, never on the root that holds the keyboard too. It is the simple way for a fixed screen; the scrolling way below lets the user drag the page while typing.
- The screen above the on-screen keyboard (Qt's `Flickable` above `InputPanel`): put the content into a page node with `overflow_y: ScrollHidden`, as tall as the window less the keyboard while the keyboard shows and as the window otherwise, holding a sheet as tall as the window; give it `.drag_scrolls(None)` and `.reveals_focus(RevealFocus::End)`. A field focused below the keyboard's top brings the page up by all it scrolls (`RevealFocus::Nearest` moves it the least instead), the finger drags and flicks the page while the keyboard shows, and when the keyboard goes the page is the window again and its offset falls back to 0. Only a move of the focus reveals, so a user who scrolled the page away from the field while typing keeps it there.
- What covers (dialog, menu, keyboard, or a sibling in the same layer that listens for events and is drawn over the node) blocks a click by key in tests and the protocol (`Covered`): a test has to hide the keyboard first, like a user.
- A dialog blocks the pointer by its layer: put the card on a backdrop over the whole window with `.layer(Layer::Modal)` and nothing under it hovers or takes a press, wheel or drag, with no listener on the backdrop. A popup (`Layer::Popup`) blocks only its own box; a press outside it reaches what lies there, after its `on_press_outside` (Qt's non-modal popup).

### Screens as data

- Every screen state worth looking at has an id in the registry and can be set up from the command line (`--screen <id>`) on placeholder data. One id is one screenshot, one tree, one row in the state table.
- A group of screens implements `select(id)`, which sets its state for the id; the shell has its own ids (keyboard, bar menu).
- A popup placed next to what opened it (a wheel over a tumbler, a menu under a button) may reach past the window near an edge: `.kept_in_window()` lets layout move it inside, so the view does not need to know where its parent lies in the window.
- A dialog, its scrim, a bottom sheet or a snackbar declared deep in the view where it is opened (inside a scrolled list, a card, a clipped panel): `.over_window()` on its host makes it cover the window whatever its parent is (`Position::Fixed` with a zero inset; set the inset or size yourself for a smaller box, percentages are of the window), and the host lays out what it holds as any flex box, so `align_items`/`justify` centre a dialog or put a snackbar at the bottom. The `snackbar` widget is such a host already: keep a `Snackbars` in the state, `show(Snack::new("Deleted").action("Undo"))` returns the task to pass on, `apply(input)` the outcome to act on (`SnackEnd::Action`) and the next task. It neither widens what its ancestors scroll nor moves when they scroll. Give it a layer (`Layer::Modal`) so the clips above it do not cut it.
- A drop zone for files from a file manager: `Element::on_files(|drop| ...)` hears `FileDrop::Hovered(paths)` while they are dragged over it (every file of the drag, delivered once the window has no more events waiting), `Dropped(paths)` when let go and `Left` when taken away or over another zone; with no zone under the pointer the first one in the tree gets them. A test drags with `Harness::hover_files` and `drop_files`, the protocol with the `hover_files` and `drop_files` inputs.
- A tooltip, menu or popover that floats against what opened it is a child of that node with `.anchored(Anchor::new(AnchorSide::Bottom).align(AnchorAlign::Center).gap(4.0).margin(8.0))`: it leaves the parent's flow and layout puts it on the chosen side of the parent's box, lined up at the start, centre or end, `gap` away from it; when the window cuts it there and the opposite side leaves more room it goes to the opposite side, and along the side it slides to stay `margin` inside the window. Give it a layer (`Layer::Tooltip`, `Layer::Popup`) so the parent's clip does not cut it. A long menu that should scroll rather than slide over its anchor takes `.fit()` on the anchor and `overflow_y: Overflow::Scroll`: where the window leaves it less room than its size, it goes to the side with more room and is cut to that room (and to the window across), and what it lost scrolls. A submenu opened by `.on_hover` on its item is a child of that item, so the pointer over the submenu (on any of its nodes, interactive or not) still counts as over the item; `.bridge()` on its anchor makes the gap between them part of the submenu for the pointer, so crossing it does not close the submenu. An anchored node is out of the scroll range of the boxes around it too (it is fixed for taffy, sized in the window), so a submenu under a scrolling menu does not make that menu scroll. A context menu with submenus is `nested_menu(cx, key, at, &items, &open, on)` with `MenuItem::submenu(children)` (`MenuItem::icon(source)` draws an image before any item's label, `{key}-item-{i}-icon`): the application keeps `open` (the path of the open submenus) from `MenuInput::Open(path)` and gets `MenuInput::Pick(path)` or `MenuInput::Close`; hover, press, Right/Enter/Space open a submenu (the keyboard focus goes into it), Left/Escape close it and give the focus back to its item.
- A view that changes with its own laid out sizes asks `ViewCx`: `viewport(key)` is the box of a scrolling node, `size(key)` the box of any node, and `content(key)` how large the content of a scrolling node is (its box and what scrolls beyond it), so a dialog shows its dividers only while `content("body").height` is taller than the body. A change of what the view read builds it again in the same frame; boxes and contents are tracked apart, so a view that reads only a viewport (a virtual list) is not built again when its content grows.
- A decoration that stands out of its parent on purpose (a badge on the corner of an icon, placed with `Position::Absolute`) is marked `.overhangs()`: without it the parent and every box above report `W-LAYOUT-003`, as they do for content that does not fit. It stays in the base layer, so a list that clips still clips it.
- A flex item whose content is wider than the room it has (a text input holding a long value, a long unbroken label) widens a row's item whose minimum size is `Auto`, as in CSS, and the box above reports `W-LAYOUT-003`: give the item next to a sidebar `min_size.width = Dimension::Px(0.0)` (the `settings` example's content card) so that the field scrolls its text instead.
- A popup that grows open (egui `animate_value_with_time`): `let open = cx.appearing("wheel", 150);` gives 0 to 1 from the first build that shows it and builds the view again each frame until it is 1; size the popup from it. Closing it (a build that does not ask) resets it, so it grows again next time.
- A look that only a held node has and that the `-pressed` variants of its colors cannot give (a key of an on-screen keyboard dimmed with its text and shown larger in a bubble over itself): `cx.is_pressed("key-5")` in the view. Only a view that asks is built again when a press goes down or up. `Harness::pose(.., Pose::Pressed)` presses for real, so the pose shows it too; a still picture with no pointer (a gallery of states) passes the held key to the widget itself.
- Animations in screenshots stand on the first frame (the "still" flag), and device data (disks, volume) comes from a fixed "reference device", so that two screenshots of the same id are identical.

### Tests that paid off

| test | what it catches |
|---|---|
| a screen over a fake backend (`harness(group, id, &backend)`, `backend.take_sent()`, `backend.update(..)`, `published(&mut ui)`) | a wrong intent, state not drawn, a click through a cover |
| pure widget logic (`state.update(msg)`, without a harness) | rules of a form, keyboard, menu |
| every registry id: no diagnostics and a name on every clickable node | overflows, a missing glyph (e.g. a keyboard layout without a font), nodes that an agent cannot find |
| random input (`Harness::monkey`) | a panic, an incremental frame different from the one computed from scratch |
| the explorer (`Harness::explore(&Explore::new(seed))`, `explore_checked` with a check of the application's state) | the same, and what only shows after a user's path: a focus left on a hidden or disabled control, a modal with no way out, a keyboard trap (a Tab tour on every new screen), a diagnostic in a state no screen id covers, a control that never does anything (a warning), whatever the check reports (a service that answered with an error); mark controls that delete or change the device with `Element::destructive` and the explorer leaves them and everything in them alone |
| every registry id swept through the poses (`ui.sweep_poses(&PoseSweep::default())`, `report.problems()` empty) | a widget that looks wrong only hovered, held or focused: a ring where the design has none, a pressed look that leaves its box, a disabled button that lights up, a diagnostic that appears only in that state |
| screenshot against reference and tree against baseline (`docs/DEBUGGING.md`) | appearance and structure |

States that belong to the application (disabled, checked, in error, a dialog open) come from the screen registry: each is its own id, and the sweep runs over every id, so each widget is seen in every interaction state of every application state. `PoseSweep { pictures: true, .. }` with `report.write(dir, id)` leaves a sheet per screen (a row per node: at rest, hovered, pressed, focused) to look at instead of clicking through the application by hand.

A selector by what is visible (`Find::text("Save").within("dialog")`) reads better than a key and catches a caption change; a key is more reliable for nodes without text. An assertion on `before.diff(&after).lines()` checks the whole effect of an input in one comparison.

#### Pitfalls from a ported file manager

- **Timers and other threads in tests.** `Task::after` and `Task::timer` do not fire in `settle()`; move the clock with `ui.advance(ms)`. What another thread sends (a file watcher, a worker through an `Inbox`) arrives in real time, so wait with `ui.wait_until(timeout, |app| condition)` instead of a loop of your own: it advances the clock 10 ms and sleeps 10 ms between looks.
- **Nothing may change by accident.** `ui.assert_no_visual_change(|ui| ui.hover("key").unwrap())` compares the frame before and after an input pixel by pixel; follow an input that starts a transition with `ui.advance(..)` inside the closure. A node that only listens to the wheel (`on_scroll`) is not lit by the pointer (no `-hover` or `-pressed` colors); any other listener lights its fill.
- **Keys of virtual lists.** The slot of a `virtual_list` keyed `grid` is keyed `grid-row-{i}`: never give a child of such a list a key with `-row-` in it (`DuplicateKey`). Keys are global in the window, so two panels showing the same list need a prefix per panel in every key.
- **Explorer and destructive shortcuts.** The explorer presses Delete and Backspace on focused nodes. `Element::destructive` covers the node and what is in it, not an `on_shortcut` on the root; an application that works on real files needs its own guard (a `cfg(test)` check that refuses a path outside the test directory).
- **Logging on stdout breaks the protocol.** `tracing_subscriber::fmt()` writes to stdout by default; with `--stdio` or `--mcp` use `.with_writer(std::io::stderr)`.
- **Text wraps by default**, also in a cell of a row of fixed height: mark a one-line cell `text_overflow(Ellipsis)`. A button label already does it, and `Button::align(TextAlign::Start)` and `Button::with_icon(icon)` build a left-aligned entry with an icon; `Button::icon_only(icon)` is a square toolbar button named after its label.
- **A menu that opens at the click** and is a child of the root takes the window position of the press (`PointerPress::window_x` and `window_y`); `x` and `y` are relative to the node that heard it, so using them places the menu wrong for any node that is not at the window's corner. `on_hover` of other nodes fires while a drag is in progress, which is what marks a drop target. `WindowOptions::maximized` opens the window maximized and `maximized_report` (an `Arc<AtomicBool>`) follows the state, so an application can save it.
- **The menu of text fields.** A window needs one `text_menu(cx, "text-menu", &self.text_menu, Msg::TextMenu)` as a child of its root and `with_text_menu(field, Msg::TextMenu)` round each field; `update` returns `self.text_menu.apply(input)`. What is picked reaches the field as Ctrl+X, C, V or A, so `on_input` hears it like typing, and `text_menu_labeled` takes the labels of a translation. See the Controls page of the gallery.
- **Alt and the logo key.** `Modifiers` has `alt` and `meta`; a character key with either held (`Modifiers::is_command`) reaches `on_shortcut` and `on_key` and types nothing into a field. Ctrl with Alt together is AltGr on Windows and types its character.
- **A wider dialog.** `dialog_with_width(cx, key, title, width, body)` when a row of radio buttons or a long label does not fit in `DIALOG_WIDTH`.
- **No compositor.** When `Could not find wayland compositor` appears, look at `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` of the process (a mock mode that changes the environment breaks it).

### On a weak device

What a slow CPU and GPU (an i.MX6 with Vivante GC2000+) asks for, each a choice of the application or of the environment:

- Only the renderers a device uses: `zelazo-shell = { ..., default-features = false, features = ["glow"] }` builds glow and the CPU renderer without wgpu (an armv7 device application: 48.6 MB to 43.9 MB, peak RSS 41 to 40 MiB). `Renderer::Auto` and `ZELAZO_RENDERER` choose among what is built; asking for a renderer that is not built fails the window with an error naming the feature, and `Auto` without wgpu goes straight to glow, then the CPU renderer.
- A device without a desktop also leaves out the cargo feature `wayland-csd` of `zelazo-shell` (on by default, so not in the list above): it is winit's Adwaita title bar for Wayland desktops without server-side decorations (GNOME), which winit makes even for a fullscreen window, running `gsettings`, `fc-match` and `dbus-send` on the main thread before the first frame (75 ms of the first frame of a device application on the i.MX6, 380 to 320 ms). Without it such a desktop gets winit's plain frame.
- A device release build that must not let the control protocol change its screen leaves out the cargo feature `live`: `zelazo-shell` and `zelazo-protocol` both with `default-features = false` (and the other features they need); `set` of a node is then refused.
- An application's own theme is a TOML file that `extends` a built-in theme (`"dark"`) or another file (`"shape.toml"`, relative to it) and names only what it changes; a color may be derived from another in OKLCH (`lighter(@color.accent, 5)`, `darker(...)`, `mix(@color.accent, @color.background, 40)`, `hover`, `pressed`, `weaker`, `stronger`), and `shades = ["accent"]` derives the `-hover`, `-pressed`, `_weak` and `_strong` colors of a seed, so a brand theme that changes `accent` names one color; with `[light]` and `[dark]` tables one file holds both looks over shared tokens (each variant extends the built-in of its scheme unless it names `extends`), and loads with `zelazo_theme::load_file` or `load_choice` as a `ThemeChoice` that follows the desktop. `--theme brand.toml` in the examples loads such a file, and a window loads it again whenever it or a file it extends changes on disk, so a theme is tried out in the running application.
- A subtree in another theme (a dark panel in a light window, a preview of a theme on a settings screen, a window of its own look): `cx.themed(&Theme::dark(), |cx| panel(cx))` builds it with a context whose theme has the dark colors and paints it in them, hover variants and the focus ring included; sizes, spacing, type and motion stay the window's, so the layout does not move. Themes are told apart by name; a node that names an unregistered one (`Style::themed`) gets `W-THEME-014`.
- Following the desktop's dark mode: `Task::follow_system_theme(light, dark)` (or `--theme system` in the examples) picks the theme the system prefers and switches on every change until a `set_theme`. On Windows and macOS winit tells the window; on Linux it needs the cargo feature `system-preferences` of `zelazo-shell` (the XDG desktop portal over D-Bus, zbus; off by default), without which the dark theme stays. A test says the setting with `Harness::set_system_scheme`. The system's reduced motion setting (the portal's `reduced-motion`, or GNOME's `enable-animations`, with the same feature; `ZELAZO_REDUCED_MOTION=1` or `0` forces it) makes every motion token of every theme jump; `Harness::set_reduced_motion` in a test. The system's text size (GNOME's `text-scaling-factor`, same feature; `ZELAZO_TEXT_SCALE=1.25` forces it) makes every `type.*` token of every theme larger apart from the zoom (`Harness::set_text_scale` with a `TextScale`), so check a screen at 1.5 for labels that no longer fit; an application with its own text size setting gives `Task::set_theme` a `theme.with_text_scale(..)`.
- Services of the window an `update` asks for through `Task`: `copy_to_clipboard` and `read_clipboard` (text), `set_primary_selection` and `read_primary_selection` (what a middle click pastes on X11 and Wayland; text fields do it themselves, a widget with a selection of its own does it from its messages), `copy_files_to_clipboard` and `read_clipboard_files` (a list of files, as a file manager copies them), `set_title` (the title of the main window follows the application, such as the current folder), `quit` (closes the application; on Android handle Escape, which is the Back key, with a shortcut placed last in the tree so that a modal layer does not hide it, close overlays first and `Task::quit` at the root: finishing the activity while the event loop runs blocks its destruction, and winit cannot start a second event loop in the reused process, so the app should `process::exit` after `run_app_in` returns).
- Screen readers need the cargo feature `accessibility` (off by default; on Linux it costs about 2.5 MB of binary, AT-SPI over D-Bus). A build with it can still switch it off at run time with `WindowOptions::no_accessibility` or `ZELAZO_ACCESSIBILITY=0`: the window makes no AccessKit adapter and never connects to the accessibility bus (peak RSS of a device application on the i.MX6 40.6 to 38.0 MiB; without the feature 37.9 MiB).
- `WindowOptions::renderer = Renderer::Glow` where wgpu cannot use the driver. The level: `Auto` tries OpenGL ES 3.0 first, which on the GC2000+ scrolls a list for the least CPU (instanced quads, 38% of a core for a list against 44% on ES 2.0); `ZELAZO_GL_API=gles2` where a driver's ES 3 is slower, and on ES 2.0 the draw calls of runs that do not overlap are merged (`ZELAZO_GL_MERGE=0` turns that off). `Renderer::CpuGl` gives the reference pixels through a GPU buffer, for a compositor that copies shared memory whole.
- `WindowOptions::gl_program_cache` keeps the linked glow programs in `~/.cache/zelazo/gl-programs` by default, so only the first start compiles them (hundreds of milliseconds on Vivante); `GlProgramCache::At(dir)` for a device whose home is read-only, `Off` (or `ZELAZO_GL_PROGRAM_CACHE=0`) to compile every time.
- Fonts the application must have on every machine (CJK, icons) go into the window options: `WindowOptions::font_bytes(include_bytes!("NotoSansCJK.ttc"))` embeds one in the binary, `font_file(path)` and `font_dir(dir)` read files at start, and `ZELAZO_FONTS=a.ttf:dir` (paths separated like `PATH`) adds more without a rebuild. They are tried after the theme's font and before the system's, so they work where the system has none; a font that cannot be read is a `warn` log line, not a failure. Tests do the same with `Harness::font(bytes)`.
- The system's fonts are scanned only when a frame first has a text the bundled and added fonts lack a character of (`Harness::system_fonts_when_missing`, the window's default); `WindowOptions::system_fonts_at_start` (`ZELAZO_SYSTEM_FONTS=1`) scans them when the window opens, `bundled_fonts_only` (`ZELAZO_SYSTEM_FONTS=0`) never.
- zelazo decodes no video: an application brings its own decoder and hands its frames to `Videos`. `examples/camera_wall/src/decoder.rs` is such a decoder for MJPEG cameras, with imagia. Copy it into an application that needs the same.
- Ctrl + and Ctrl - zoom a window's application in browser steps from 0.5 to 3 over the display scale, Ctrl 0 back to 1 (the layout gets fewer or more units, as a larger display scale gives); `WindowOptions::no_zoom_keys` hands those keys to the application instead, and protocol `window {zoom}` sets it.
- `WindowOptions::caret_blink` (`CaretBlink::Every(duration)`, the half period, 530 ms by default as on Windows, or `CaretBlink::Steady`; `ZELAZO_CARET_BLINK=0` makes it steady) and `WindowOptions::wheel_step` (`WheelStep::new(units)`, how far a notch of a mouse wheel scrolls, 40 units by default as in egui; a wheel that reports pixels scrolls by those): system and accessibility settings of the window, not theme tokens.
- `WindowOptions::max_frame_rate` (or `ZELAZO_MAX_FPS=N`) caps the frames a second where fewer, larger steps are acceptable: a list scrolled with glow at 30 frames costs 36% of a core instead of 38% at 35, at 20 frames 27%.
- The release profile of the application: `lto = "fat"` and `codegen-units = 1` leave out the code nothing calls and pack the rest, so fewer pages of the binary become resident. An armv7 device application: binary 43.8 to 36.7 MB, peak RSS 3 MiB lower on every screen measured (list 40 to 37 MiB), the list scrolled for 36% of a core instead of 38%; the build takes 5.5 minutes instead of an incremental half minute, so keep it for the device build.
- Without a usable GPU (`Renderer::Cpu` or `CpuGl`) a video scaled to its box costs a bilinear sampling per pixel, about a second per frame for a 640x360 camera on a Cortex-A9; `WindowOptions::cpu_video_nearest` (`ZELAZO_CPU_VIDEO=nearest`) copies the nearest pixels instead (camera_wall: 1 to 10 frames a second). A node with `Style::pixelated()` is scaled by nearest pixels by every renderer, whatever the switch says.
- A spinner made of `Polyline::spinning` lines turns without a view built again; a timer ticking the view every frame for it costs a weak CPU half again as much.
- A border on some sides only (a filled text field's bottom line, a divider along one edge of a cell): `Style::border_sides(Side::Bottom, Side::Bottom)` draws the `border` along the sides from the first clockwise to the last; a square corner at an open end reaches the edge of the box, a rounded one is drawn halfway. Two opposite sides only are two nodes. The outline of an outlined text field open around its floating label is `Style::border_gap(start, length)` instead.
- A panel that slides or a key that grows while held: `Style::translate(x, y)` / `Style::scale(s)` with a `motion` token on the same node. The view only says where it should be; the animator draws the way there without building the view, laying out or painting again, where an `appearing` value builds all three every frame. Layout keeps the box, so a slid-out panel still takes its room; the pointer finds it where it is drawn (where it will rest while it moves). A toast that slides in when it appears: `Style::enter_from(x, y)` (or `enter_scale(s)`) with a `motion` on the node; it is drawn there in the frame it appears in and moves to its place as its colors fade in (not in the window's first frame).
- A turned label or card: `Style::rotate(degrees)` (clockwise). The node and everything in it are drawn upright into a picture of their own, which is drawn turned, and the pointer finds them where they are drawn; a turned subtree costs a CPU raster of its picture whenever something in it changes, so keep what changes every frame out of it. With a `motion` on the node it turns to a new angle over the motion; keep calling `rotate` (also with 0) on a node that turns back upright, since only a node without `rotate` has no layer.
- A frosted panel: `Style::backdrop_blur(12.0)` with a translucent `fill` on the same node; what lies under the box shows through blurred. It costs drawing what lies within its reach once more and two blur passes per frame that repaints it, so keep such panels few and not much larger than needed.

### On Windows

- The main thread has 1 MiB of stack (8 MiB on Linux) and the window runs the application on it. The deepest tree the IR allows (`MAX_DEPTH`) passes frames, clicks and typing in a debug build with 512 KiB (`deep_stack.rs`), so the framework leaves an application half of it; a recursive `update` or a large value on the stack of `view` is what overflows. Move such work to `Task::run`, or give the binary more with `-C link-arg=/STACK:8388608` for the MSVC target in `.cargo/config.toml`.
- A release build meant for users carries `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, otherwise a console window opens beside it; stderr then goes nowhere, so an application that wants reports from users writes its own log file.
- The control connection is a loopback port there (`--control 127.0.0.1:0` prints the port it got); any other address is refused, which also keeps Windows' firewall prompt away.
- Without a GPU (a remote desktop, a virtual machine) wgpu draws on WARP; `ZELAZO_GPU_SOFTWARE=1` shows what such a user sees.
- Checkouts need `.gitattributes` with `eol=lf` when tests compare text files (goldens, digests, film scripts): Git for Windows turns them into CRLF otherwise.
- `FileDialog` there runs `powershell.exe`, which takes about half a second to show the chooser.

### The global allocator

A window frees the last view on a thread of its own (`zelazo-discard`) while the window thread builds the next one; glibc's `malloc` frees a block into the arena of the thread that allocated it, under that arena's lock, so the two threads queue on it. An allocator with remote free lists avoids the lock, and it is the largest single lever on the window thread. The framework stays on the system allocator (no C linked in by default); an application chooses for itself:

```toml
[dependencies]
mimalloc = "0.1"
```

```rust
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
```

Measured in a window on the CPU renderer (Xvfb, 2026-11-21): `cost_slider` 442-461 to 612-645 fps, `cost_checkbox` 486-489 to 625-642, `card_spot_500` 284-296 to 352-353, `ui_spot_5000` 204-207 to 249-250, `ui_full_1000` 123 to 139-141, `card_full_500` 80 to 90-93, `ui_spot_20000` 59 to 66, `card_spot_2000` 65 to 66. It costs memory: peak RSS in a release build (2026-11-23) went 53 to 97 MiB for `cost_slider`, 69 to 106 for `card_spot_500`, 80 to 131 for `ui_spot_5000`, while the frames rose 16-26%. mimalloc is C compiled statically by `cc`, so a cross build for a device needs a C compiler for the target (the one its linker comes from). Measure it on the device before keeping it. `just benchmark` runs zelazo with both allocators (`zelazo-mimalloc`, the benchmarks binary with its `mimalloc` feature) and `docs/results/DIFFERENCES_PERFORMANCE.md` has a table "zelazo by allocator", so a change that shifts the gap shows in the next run.

### What is not there yet

Open work is in `docs/TODO.md`. Text is drawn whole wherever its shaped glyphs reach past its box (stacked marks, overhangs, italics), except a line with `TextOverflow::Clip`, which is cut at its box.


## 11. Checklist for a new application

1. `cargo new`, depend on `zelazo` with the features you need (section 2), copy `[lints]`, profiles and `rustfmt` from the `rust-setup` skill.
2. Write the `justfile` of section 5 and the `CLAUDE.md` of section 8.
3. Write the model and the service traits first, with the mock and its delay profile; then the first screen over the fake backend, with a registry id.
4. Add `--screen`, `--png`, `--stdio` through `cli::Common`; make `just shot` work.
5. Add the tests of section 7, point `just screens` at the registry (`tools/visual/screens.json` shows the format) and run it once to have a baseline in data_storer.
6. Only now add screens. Each one: id, test, explorer, comparison.
