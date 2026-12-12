# Finding bugs in a zelazo application

The order that gave an answer fastest in the device application port (150 screens, pixel for pixel against the reference). Every step works without a window and without an X server; a window is needed only in the last one. Protocol methods: `docs/PROTOCOL.md`, the agent path: `docs/AGENTS.md`, comparing screens: `docs/SCREEN_COMPARISON.md`. Every option, environment variable and method in one table, and the practice against regressions: `docs/DEBUG_AND_REGRESSION_GUIDE.md`.

## 1. What the framework already knows: diagnostics

Every frame collects diagnostics (`Diagnostic` with a code, a node path and a hint) instead of panicking. A harness test fails when any is left (`Harness::assert_clean`, exceptions explicitly via `allow(Code::...)`), and the protocol returns them with the `diagnostics` method. The most common ones when porting a layout "to the pixel":

| code | meaning | usual cause |
|---|---|---|
| `W-LAYOUT-003` | content sticks out of a box that neither clips nor scrolls | text in a box shorter than the line or wider than the parent by a fraction of a pixel (round widths from text measurement up); a node shifted by a pixel outside its parent; the message names the descendant furthest out (`furthest out: <key> (WxH at x,y, Npx past the edge)`, also in `data.furthest_out`), so every ancestor that reports the same overflow points at the one culprit; a node that stands out on purpose is marked `.overhangs()` |
| missing token | a style points at a token the theme does not have | a typo in the name, a `-hover`/`-pressed` variant not generated for a new color |
| `MissingGlyph` | the fonts lack a character | a CJK keyboard layout without a fallback font |
| `W-APP-006` | `Task::focus` names a key the view built after the update does not have | a typo in the key, or the field is built only in a later state |
| `E-APP-005` | the incremental frame differs from the one computed from scratch | a framework bug, not an application one: report it with the message log (`record`) |

When a layout looks stale, run with `ZELAZO_LAYOUT_MEMORY=0` (frame computed from scratch): if the symptom disappears, it is a frame memory bug in the framework. `ZELAZO_CHECK_MEMORY=1` keeps the memory and compares every window frame with one from scratch, so the first stale frame is reported as `E-APP-005` (in the log and in `diagnostics`) while you click through.

## 2. What is on the screen: the tree instead of a screenshot

`tree` (protocol) or `Harness::tree()` gives every node with its key, role, name, text, state, rectangle, layer and what covers it. The filters `within`, `interactive`, `text`, `visible`, `on_screen` cut the answer down to a few lines. Questions the tree answers faster than an image:

- "Why does the click not work?": `covered_by` (a dialog, the on-screen keyboard or another control lies over the node's centre; the harness then returns `Covered`), `state.disabled`, no `interactive` (a forgotten `on_press`).
- "Where exactly does this text stand?": the `rect` of the text node; layout rounds rectangles to whole pixels, so a shift of 0.25 changes nothing, and 0.5 gives a whole pixel.
- "Do two widgets have the same key?": the selector returns `Ambiguous` with a list of keys.

## 3. What changed: `diff` after every input

After `input` call `diff`: you get sentences about what appeared, disappeared, moved and changed since the last `tree`/`diff` ("label \"Saved\" (banner): text \"Saving\" -> \"Saved\""). A scrolled list is one sentence, a replaced page two. An empty `diff` after a click means the message did not change the view: check `message` in the `input` response (which message `update` received) and the state in `update`.

The same between versions: `cargo run -p zelazo-test --example tree_diff -- old.json new.json` on trees saved with `--tree`. The port application keeps the trees of all screens as a reference point and after every change to a shared widget reads which screens moved and how (a change of the text line position: 58 of 72 screens, each with a list of labels shifted by 1 px).

Colors are in the tree too, when you ask for them: `tree` and `diff` with `paint: true` give for each node the `fill`, `border` and `ink` of that frame as `#rrggbb[aa]` (after theme, state and with a transition in progress). "The button does not react to hover" or "the focused field has the wrong line color" is checked with one question instead of a screenshot: `button "Login" (welcome-login): fill "#95ccff" -> "#a5d4ff"`. The color question also found, along the way, a state nobody had noticed in the screenshot (a text field lightened under the pointer, 15% white).

On the comparison server (data_storer) the same sentences stand next to every screen of the comparison of two versions: the tool sends a screen description (`<screen>.elements.json`) alongside the image, so a regression like "the button moved down by 2 px" or "the text disappeared" is read in words (`docs/SCREEN_COMPARISON.md`).

A widget that looks wrong only in some state (a frame around a field while the finger is on it, a pressed button that grows out of its box, a disabled button that lights up under the pointer): `poses` in the protocol or `Harness::sweep_poses` in a test puts every interactive node through hover, press and keyboard focus and names the fault (`ring_after_pointer`, `paints_outside` with the part and both rectangles, `disabled_reacts`, new `diagnostics`) together with sentences of what changed (`button "Login" (welcome-login): fill "#95ccff" -> "#a5d4ff"`); with pictures it writes a sheet of every node in every state, so a wrong look is seen next to the right ones. `input` `pose` holds one node in one state for `tree {paint: true}` or a `screenshot`.

## 4. Time under control

The application clock stands still until a test moves it: `Harness::advance(ms)`, in the protocol `clock` with `advance_ms` or `wait` with `advance_ms`. Timers (`Task::after`), holds (`Hold`), tooltips and color transitions happen exactly then. One advance stops the clock at everything that comes due on the way, earliest first, as a window wakes for each: a timer set by the message of a timer fires within the same advance, so a clock ticking every second ticks three times in `advance(3000)` (before, the clock jumped and only the first tick came). A "sometimes does not work" bug usually stops being random once time is an input of the test. Data from threads and services enters one way (`Inbox`), so `wait` on a node pumps it until done or until `timeout_ms`.

## 5. Reproducing a bug: `record` and `replay`

An application with `Server::with_replay` returns the message log (`record`), and `replay` plays it back in a fresh application. The log from a session where something went wrong is a ready regression test: effects (`Task`) are skipped, because their results are already in the log. Random input (`Harness::monkey(seed, steps)`, `tests/monkey.rs` in every example) finds panics and `E-APP-005`; the same seed gives the same steps, and the error prints the steps that led to it.

The state a test ended in, or failed in, without changing the test: `ZELAZO_TEST_SHOTS=<dir> cargo test ...` makes every `Harness` write its last frame and tree into `<dir>` when it is dropped (`<test name>.png` and `<test name>.tree.json`; a second harness of the same test gets `-2`, and a test that panicked still leaves its look). `Harness::leave_last_look(dir, stem)` writes the same at any moment of a test.

## 6. Pixels

Only when the tree matches and the image does not: `--png` of one screen (tens of ms, CPU renderer, identical on x86_64 and aarch64) and a comparison with the reference. Three tools over a plain PNG proved themselves in the port: the percentage of pixels over the tolerance with a heat map (reference, ours, difference side by side), the same crop enlarged 4 times (reference on the left, ours on the right) and the text ink rectangles in both images (first and last row with pixels other than the background): the last one immediately says "our text stands one pixel higher", which is visible neither in the percentage nor to the naked eye. A text shift of a pixel looks like doubled letters in the difference map, thinner text (a different coverage gamma) like an outline alone.

Text: zelazo puts glyph origins on whole pixels vertically and on quarter pixels across (`GLYPH_STEPS`), as egui does. Where a line still sits a pixel off against a reference, shift it with `Style::text_shift` and check size by size.

## 7. The window

`--debug-overlay` (or `ZELAZO_DEBUG_OVERLAY=1`, in the protocol `window` with `debug_overlay`) shows the outlines of repainted regions, paint and present time, the time of each stage of the frame (`view`, `layout`, `scene`, `raster`) and the renderer counters (F12 toggles it in every window); the same stage times are `stages` in the `window` method and in `stats.window`, and `Harness::stages` in a test, so a slow frame names its slow stage before any profiler is started (a view that takes milliseconds wants `memo`, a layout that does wants fewer nodes solved - see `kept`; `last_paint_us` far above `layout + scene + raster` is the renderer or the driver). The stages are measured where the frame is built, so they are also right for a frame built while a control request was answered, which `last_paint_us` does not count, and `view` holds every view built since the frame before, which is before the paint began; `--gui --control SOCKET` gives the same protocol on a live window (agent clicks and mouse at once). The switches that change the render path when the bug is visible only in the window (`ZELAZO_RENDERER`, `ZELAZO_RENDER_THREAD`, `ZELAZO_GL_API`, `ZELAZO_PARTIAL_PRESENT`) are in the table of `docs/DEBUG_AND_REGRESSION_GUIDE.md`. `just test-window` runs real windows under Xvfb.

Every window reports when it opens: build (debug or release), system, CPU, the environment variables that steer windowing and graphics, every graphics backend tried with its error, the one used and what draws. With a `log` logger installed (`log::max_level()` above `Off`) the lines go to it under target `zelazo` (info, warn when the window failed), so they end up in the application's log files; without one they go to stderr prefixed `[zelazo]`; `WindowOptions::startup_report` hands them to a function of the application instead (a logger that keeps only the application's own info lines drops target `zelazo`). When no graphics adapter can be used, or the one found is known to leave the window blank (Vivante GL, `TO_REPORT.md` WG-5), `Renderer::Auto` draws with the CPU renderer and the `drawing:` line says why; `ZELAZO_RENDERER=gpu` fails or uses the adapter anyway. The report also gives the size the window asked for and the size it got; a fixed or borderless window that ends up another size (at start or on a later resize) logs a warning with the difference, since its fixed layout is then cut or padded. On Wayland the shell asks again for the size of such a window right after creating it, because winit fits the first size into the work area less the title bar (`TO_REPORT.md` WI-4). `ZELAZO_QUIET=1` silences them.
