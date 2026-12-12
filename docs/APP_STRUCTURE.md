# Application structure: many crates, logic separate from the GUI

A pattern written down from porting a large device application (over 150 screens, a fixed window, network services) from egui to zelazo. A small application needs none of these layers: one crate with `impl App` is enough (`examples/editor`). The following is worth introducing when screens keep growing or several people or agents work on the code at once.

## Layers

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

## The seam: snapshot and intents

A screen never calls a service. It reads an `Arc<Snapshot>` (cheap, on every view build) and sends an `Intent`; nothing blocks and nothing waits. The runtime executes the call on its own thread, publishes a new snapshot and wakes the window:

```rust
let inbox = zelazo_app::Inbox::new();
let published = inbox.clone();
let backend = runtime::start(&config, Arc::new(move || published.send(Msg::Backend)));
// ...
run_app(shell, options, |harness| Server::new(harness.listen(&inbox)))
```

`Inbox` is for what has no end (successive service states, bus events); a single query with a result is `Task::run`. A message from `Inbox` reaches `update` like any other and is in the log, so replay reproduces it. Every state a service can be in (loading, error) must have its own drawing on the screen that depends on it.

## A screen group with its own messages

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

## The screen registry

Every screen state worth a screenshot has a fixed id (`starting_login_error`). `select(id)` sets the state, and the binary accepts `--screen <id>`; with `--png` it takes a screenshot without a window and without an X server (tens of milliseconds), with `--stdio` it exposes that state under the protocol. The same ids serve tests ("every screen without diagnostics"), random input (`Harness::monkey`) and comparing appearance between versions or implementations. Animations in such a run stand on the first frame (the application clock does not run by itself), so a screenshot is repeatable without a separate "still" mode in every widget.

## Testing a screen without services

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

## A custom look

An application with its own design (pixels from Qt, Figma) does not tune the `zelazo-widgets` widgets, but has its own widget crate on the same primitives and its own theme: a TOML with `extends = "dark"`, the design's colors as additional tokens (constants in `tokens.rs`, best generated together with the theme), `-hover` and `-pressed` variants for everything that gets pressed, one typography token per used size. A widget gets a rectangle in the parent's layout (absolute position) or leaves placement to flex; both styles can be mixed in one tree. Ready-made behaviors (text field, scrolling, focus) are taken from `zelazo-widgets` and `zelazo-behavior` with its own look (`FieldLook`), not rewritten.
