# Debugging and regressions

How to look into a zelazo application and how to keep a screen from changing unnoticed: the order of questions that finds a bug fastest, every switch there is, and the practice against regressions. Every step works without a window and without an X server; a window is needed only in the last one. Protocol methods: `PROTOCOL.md`; for an agent "The agent path" below is the place to start; comparing screens: "Screen comparison and regression protection".

## Finding a bug

### By symptom

| what you see | open first |
|---|---|
| a text is cut, missing, ends in `...`, breaks inside its words, lies over another text or is too faint | `--lint desktop` (with `--png a.png` for the picture), `lints` in the protocol ("What a user cannot read or reach" below); `--fit` beside it also tries larger text, a smaller window and longer texts |
| a control is missing, off the edge, or a press on it does nothing | `lints` (out of reach, covered, no size), then `covered_by` and `state.disabled` in `tree` (section 2) |
| a list or page does not scroll, or what stands under it is gone | `lints`: `unbounded_scroll` says the box is as long as its content, which boxes around it miss a `min_size` of 0 and how much it pushed out |
| a page or list is squeezed into a few lines while the window below it is empty | `lints`: `squeezed_scroll` names the box around it that does not grow |
| the window says nothing and you suspect a fault | its log: every new `Diagnostic` is told there once ("What the log of a window says" below) |
| something stands in the wrong place or has the wrong size | `diagnostics` (`W-LAYOUT-003`, section 1), `set` with an empty patch for the layout the view gave it (section 2) |
| what is copied does not reach another application, or a paste brings nothing | the log line `clipboard: ...` of the first copy or paste, which says the way it goes (Wayland, X11, X11 through XWayland, only this process), `clipboard` in the answer of `window`; `ZELAZO_PLATFORM` |
| a press works, but the screen does not change | `diff` and `messages` after the input (section 3), `W-APP-007`, `W-APP-009` |
| a look is wrong only hovered, pressed or focused | `poses` (section 3) |
| a field or button loses the focus or the caret while it is used, a drag breaks off, a color jumps instead of easing | `lints` after doing it: `changing_key`; a window tells it in its log |
| the frame is long, scrolling stutters | `ZELAZO_SLOW_FRAME=20` and read the log, or `slow_frames` in the protocol ("Why a frame is slow" below); F12 for the numbers of every frame (section 7) |
| somebody saw a stutter, and it does not come again when you look | have them run it with `--session FILE` or `ZELAZO_SESSION=FILE` ("A whole session in a file" below) |
| the window hangs: it answers no press and does not redraw | its log after 2 s, or any request to it after 10 s (error -32010): both name the message whose `update` (or the `view`) has not come back ("A window that stands still" below) |
| the window draws while nothing happens | the log (100 frames for nothing within 10 s are told with their cause), `unchanged` of `slow_frames`, `causes` of `window` with `frames: true`, `tools/frame_pacing.py` (section 7) |
| something about the screen is wrong and you do not know what | F12: what a user cannot read or reach is outlined in red with two words on it, and told on the panel |
| it flickers | `frames` with `keep` (section 4) |
| it happens only sometimes | `explore`, `monkey` and `record` (section 5), `ZELAZO_CHECK_MEMORY=1` (section 1) |
| the keyboard focus is lost from sight, or its ring is cut | `--lint desktop`, or `poses` with `focused` (section 3): `unseen_focus`, `cut_ring` |
| the pixels are wrong and the tree is right | `screenshot {"source": "window"}` and `just replay` (section 6) |
| only on one machine | the startup report (section 7) |

The numbered sections are the order that gave an answer fastest in the device application port (150 screens, pixel for pixel against the reference).


### 1. What the framework already knows: diagnostics

Every frame collects diagnostics (`Diagnostic` with a code, a node path and a hint) instead of panicking. A harness test fails when any is left (`Harness::assert_clean`, exceptions explicitly via `allow(Code::...)`), and the protocol returns them with the `diagnostics` method. The most common ones when porting a layout "to the pixel":

| code | meaning | usual cause |
|---|---|---|
| `W-LAYOUT-003` | content sticks out of a box that neither clips nor scrolls | text in a box shorter than the line or wider than the parent by a fraction of a pixel (round widths from text measurement up); a node shifted by a pixel outside its parent; the message names the descendant furthest out (`furthest out: <key> (WxH at x,y, Npx past the edge)`, also in `data.furthest_out`), so every ancestor that reports the same overflow points at the one culprit; a node that stands out on purpose is marked `.overhangs()` |
| missing token | a style points at a token the theme does not have | a typo in the name, a `-hover`/`-pressed` variant not generated for a new color |
| `W-RENDER-004` | boxes in a text: no font has the character | an emoji, or CJK typed with such a keyboard layout, with the bundled fonts only; add a font (`WindowOptions::font_bytes`) |
| `W-RENDER-002` | a gap in a text: the font has the character in a form that is not drawn | a glyph in color higher or wider than 2048 px, an old font of black and white bitmaps, a broken font file |
| `W-RENDER-005` | a one-color SVG is drawn as a picture, so it stays white | `SvgSource::to_string()` given to `Element::image` instead of the source itself |
| `W-RENDER-006` | the window drew on with another renderer or a new device after the one it had failed; the message names both and the error | a driver reset, a graphics card gone after sleep, a window larger than the card can draw, a panic in a renderer; the window may be slower from then on, and a restart tries the first renderer again |
| `W-APP-002` | a handler is attached for an event its node never gets | `on_change` on a role that has no value, `on_scroll` on a node that does not scroll itself (`overflow_x` or `overflow_y`; the turns of the wheel are `on_wheel`) |
| `W-APP-006` | `Task::focus` names a key the view built after the update does not have | a typo in the key, or the field is built only in a later state |
| `W-APP-007` | an update returned `Task::keep_view` but the view built after it differs from the one before | the update changed something the view reads after all (a loading mark, a count), or the view reads state another thread changes (an icon index finished in the background); the message names the first node that differs. Not checked after a timer whose clock moved since the build: a view may read the clock |
| `W-APP-008` | `Task::open_url` got an address that is not `http`, `https` or `mailto`, so nothing was opened | a bare `example.org` without its scheme, a local file (open it with the application's own code), a space that is not percent-encoded |
| `W-APP-009` | a subtree `ViewCx::memo` kept would be built otherwise now | a field of the state that the subtree shows is missing in its `deps`; the message names the memo, the first node that differs and what it showed and should show |
| `W-APP-010` | the view built twice in a row from the same state differs | a `HashMap` or `HashSet` made in the view and walked, the clock of the system or a random number read in the view, a counter behind a `Cell` or an atomic |
| `W-APP-011` | a text typed or pasted into a `text_input` or `text_area` would make it longer than 16 MiB, so nothing was put in | such a text belongs in a `code_editor`, which lays out only what is in view; a plain field needs about 60 bytes of memory for each letter, twice that in one line |
| `E-APP-005` | the incremental frame differs from the one computed from scratch | a framework bug, not an application one: report it with the message log (`record`) |

When a layout looks stale, run with `ZELAZO_LAYOUT_MEMORY=0` (frame computed from scratch): if the symptom disappears, it is a frame memory bug in the framework. `ZELAZO_CHECK_MEMORY=1` keeps the memory and compares every window frame with one from scratch, so the first stale frame is reported as `E-APP-005` (in the log and in `diagnostics`) while you click through.

### 2. What is on the screen: the tree instead of a screenshot

`tree` (protocol) or `Harness::tree()` gives every node with its key, role, name, text, state, rectangle, layer and what covers it. To read a screen rather than compute with it take `tree {"outline": true, "on_screen": true}` (`TreeDump::outline` in a test): a line per node that says something, `button "Save" (save) disabled 16,56 71x32`. The filters `within`, `interactive`, `text`, `visible`, `on_screen` cut the answer down to a few lines. Questions the tree answers faster than an image:

- "Why does the click not work?": `covered_by` (a dialog, the on-screen keyboard or another opaque node lies over it; the harness then returns `Covered`; a node that hears the pointer and paints nothing takes the press too and only the refusal of the click names it, as `unreachable_control` of `explore` does), `state.disabled`, no `interactive` (a forgotten `on_press`).
- "Where exactly does this text stand?": the `rect` of the text node; layout rounds rectangles to whole pixels, so a shift of 0.25 changes nothing, and 0.5 gives a whole pixel.
- "Why is this box here, or this wide?": `set {"node": {"target": {"key": "pane"}, "patch": {}}}` answers with the layout and style the view gave it; with a guess in the patch (`{"layout": {"margin": {"right": 0}}}`) and `diff` after it the guess is checked without a rebuild.
- "Do two widgets have the same key?": the selector returns `Ambiguous` with a list of keys.

### What a user cannot read or reach

`diagnostics` tells of a tree that is wrong by itself; the lints tell of a screen that is hard or impossible to use. All but `changing_key`, which is watched for as views are built, look at one finished frame, only when asked (2 to 16 ms for a gallery page of 100 to 500 nodes in a release build), so they cost nothing otherwise and never fail a test by themselves. Ways in: F12 in a window (the faults outlined in red, looked for once the screen has rested for 300 ms and every 2 s while it does not; with the `phone` rules on Android), `--lint desktop|phone` (prints them, the diagnostics and the faults of the keyboard focus, which it gives to every control in turn, exit 1 with a fault or an error; `--png FILE` beside it writes the picture too), `lints` in the protocol and `zelazo_lints` over MCP (typed: `kind`, `key`, numbers, `hint`), `Harness::design_lints` in a test, `--explore SEED --explore-design desktop` or `Explore::design` on every screen the explorer comes to. The same fault in every row of a list is one entry that names the other rows (`LintGroup`), so are texts hard to read of one pair of colors, and what is out of sight only because of an unbounded list is counted with the list instead of told by itself.

A screen that is right for its author may not be for a user with larger text, a smaller window or another language. `--lint desktop --fit`, `lints` with `fit: true` and `Harness::unfit` lay the same screen out with text 1.25 and 1.5 times as large, in a window a quarter narrower and one a quarter lower (not below 320 x 240), and with every text accented and a third longer (`Harness::set_longer_texts`, no translations needed), and tell only what the screen as it is does not have, each fault once with the mildest case that breaks it: `fault with a text scale of 1.5: the text of files-title-modified ("Modified (UTC)") is cut off by files-head-modified`. Motions are off meanwhile, so nothing is judged on its way to its place. The screen is put back afterwards, scroll offsets and focus included; the application hears of the window sizes and the rows in sight as when a user resizes the window. Texts in fields, texts colored in parts and numbers are not made longer. `--explore SEED --explore-fit` (`fit: true` of `explore`, `Explore::fit`) does the same on every screen the explorer comes to, so also in dialogs and menus.

| kind | meaning | usual cause |
|---|---|---|
| `cut_text` | letters, or the whole text, are cut off where no scrolling brings them back; `by` names what cuts them | `TextOverflow::Clip` or a box with `Overflow::Clip` that is too small, a row of a fixed height lower than its line |
| `lines_left_out` | a text on one line has more lines and nothing says so | an error message with a line break in a label that does not wrap |
| `shortened_text` | an ellipsis, and no tooltip (`Node::description`) on the text or around it says the whole, and it is not in a `table`, `tree_view`, `virtual_list` or `virtual_grid`, which tell it themselves; a fault when not one letter is left, else advice | no `with_tooltip` on a file name; a column squeezed to nothing by its neighbours |
| `broken_word` | a word of at most 24 letters is broken across lines, in a text that may break its words (`TextOverflow::BreakWords`) | a column squeezed by its neighbours: a long name beside a message |
| `overlapping_text` | the ink of two texts meets with nothing opaque between them | absolute positions worked out for another font size, a label over a value |
| `covered_text` | letters lie under an opaque box or a film of the same layer drawn after them (`by`, `hidden` of 1); with `scrolls` no scrolling takes them out from under it. Advice when the whole text is hidden, since a page may be laid over another | a badge or a neighbour that is wider than its place, a bar laid over the end of a list without `padding` as high at the end of it |
| `under_scroll_bar` | a tenth of a text or more at the edge of a box that scrolls lies under its bar, which is drawn over the content | a number or a mark at the right end of the rows of a list without padding there |
| `out_of_reach` | less than half of a control can be brought into sight | a row of buttons that neither wraps nor scrolls in a narrow window |
| `no_size` | a control, a progress bar or a separating line without a width or a height | an icon button whose picture has no size, `shrink` in a full row, a progress bar in a row or a table cell without `grow` |
| `covered_control` | every press on it lands on something else of its layer | a transparent box with a listener drawn after it |
| `larger_than_window` | a popup or dialog beyond the window that does not scroll | a fixed size, a long list in a dialog |
| `unbounded_scroll` | a box with `Overflow::Scroll` that is as long as its content and runs out of the window | a parent without a height; `grow: 1.0` without a zero height; a box around it without `min_size` 0 (`grown` names them); `Element::takes_rest` sets all of it |
| `squeezed_scroll` | a box that scrolls down (at least 24 units hidden) though a column around it has at least 24 units left empty | a box between the two without `grow` (`still` names it); one with a height or a `max_size` anywhere on the way is short on purpose and left alone |
| `pointer_only` | Tab stops at a node that hears only the pointer, so no key does anything there; advice for one that is dragged | `on_pointer_up` or `on_pointer_down` where `on_press` was meant |
| side cut (`HarnessCore::side_cuts`, in `check_screen`) | any node in sight, not only text, that a clipping box cuts off at the left or right by more than 2.5 units; what scrolls sideways, sits in a text field or is a table column is left out | a button or a list row wider than the box around it, a combo box list narrower than its longest value |
| `cut_box` | a box that reaches past the window or past a clipping box, with cut texts and lost controls of at least three kinds in it, told once instead of one by one (`cut`, `first`) | a fixed height or width larger than a smaller window, a box that does not shrink |
| `content_out` | only with `--fit`: `W-LAYOUT-003` in a case the screen as it is does not have, what is in a box reaches out of it | a bar or a row of a fixed height whose line of text grew, a button in a column of a fixed width |
| `nested_scroll` (advice) | a box that scrolls inside another that scrolls the same way | a list in a page that scrolls |
| `unseen_children` | 300 children or more with fewer than one in ten in sight | a list built whole instead of `virtual_list` |
| `stretched_picture` | a picture or a film drawn more than a tenth wider or higher than its own shape (16 pixels or more each way; a smaller one is a pattern meant to be stretched) | `Style::fit` left at `MediaFit::Fill` in a box of other proportions |
| `blurred_picture` (advice) | a picture drawn over at least twice as many physical pixels as it has | a thumbnail or an icon used larger than it is, a window of scale 2; `Style::pixelated` says that it is meant |
| `hidden_work`, `oversized_picture` | nodes built under an opaque sheet; a picture decoded at twice the drawn pixels or more both ways, over 1 MiB for nothing (`with_picture_waste`) | the page still in the view under a full-window dialog; thumbnails decoded whole |
| `changing_key` | a node came back under another key when it was used, or three times and more without the user doing anything: the framework takes it for a new one, so the focus, the caret, a drag and the scroll offset are gone and no transition runs. Advice when nothing in it can have the focus | a value or a state in the key (`cpu-42`, `like-true`, `name-{length}`), a counter; a page, a notice or a line of a log that gives way to the next one is left alone |
| `low_contrast`, `small_touch_target` | text too close in color to what is painted under it, measured in the frame, a part of a text with a color of its own too (`part`), advice when only the `opacity` of a node around it makes it faint (`faded_by`); with the `phone` rules controls below 44 units | an application's own colors, a hover color |

What is meant is left alone: what is in a section folded to nothing, in a box whose content the application moves itself (it listens for a drag, a scroll or a pinch), covered by a popup or dialog, on its way to another color or place, in a window of its own the user drags about, faded out or turned (`Style::translate`, `scale`, `rotate`). A text cut across in a table is advice, since the user sets the widths of its columns. Advice is told only when asked for (`with_advice`, `advice: true`; the command line always tells it).

### What the log of a window says

A window tells every `Diagnostic` of a warning or worse the first time it shows, as one line on `log` (on stderr when the application installed no logger). The same fault in many rows is one line that names how many (`DiagnosticGroup`), a node that reaches out of several boxes is told at the innermost, and after 8 different faults of one code the rest of that code is left out. `diagnostics` in the protocol always has the full list of the frame. A control that loses its focus because its key changes (`changing_key`) is told there too, once for its place in the view.

### Why a frame is slow

Every frame is counted with what it cost, and the slowest are kept with the stage to blame, what it did and what mends it most often, as one sentence:

```text
a frame took 63.0 ms, 61.0 ms of it in `update` for Load (Press of `open`) (view 2.0 ms); drawn for message Load (event); the window answers nothing while `update` runs: do the work in Task::run and take its result as a message
```

Ways in, all over the same numbers (`zelazo_test::SlowFrame`):

- A window says it by itself in the log (target `zelazo`, stderr without a logger) when a frame, or messages that brought no frame, took more than 250 ms of work, one line in 5 s at most; opening the window and waiting for the display do not count. `ZELAZO_SLOW_FRAME=20` tells of every frame that held the window for more than 20 ms, `0` of none; `WindowOptions::slow_frame` (`SlowFrameWatch { threshold, report }`) hands them to a function of the application instead.
- `slow_frames` in the protocol (`zelazo_slow_frames` over MCP): ask with `anew: true`, do what is slow, then ask without. The answer has `lines` to read, `slowest` with the numbers, how many frames were over one refresh of the display (`budget_ms` changes that) and how many came out `unchanged`, built for nothing.
- Timing frames in a test (release build): `harness.set_raster(Raster::Incremental)` first. A harness paints every frame twice by default (`Raster::Checked`: whole, and the repaint of its damage to compare), so a tick that a window repaints in 0.05 ms reads as 13 ms of `raster`; then `Harness::frame`, `Harness::stages` and `damage_area_percent` of `Harness::stats` tell what the frame costs a window.
- `--explore SEED` ends with the slowest frame of the run; `StepRecorder` explains a step of more than 500 ms; the F12 panel has how many frames were slow and what the worst was for; `Harness::take_slow_frames` in a test. Without a window the cost of painting is not in it, nor that of the harness's own checks.

| blamed stage | meaning | mended most often by |
|---|---|---|
| `update` | the application's own code for a message, with the effects that run at once (reading the clipboard) | a task (`Task::run`, `Task::stream`) and its answer as a message |
| `view` | building the view; the sentence says how many times and for what (for the size of a node the view read, which then changed) | results kept in the state instead of worked out in the view, `ViewCx::memo`, `virtual_list` |
| `layout` | boxes worked out and placed, text shaped for the first time | fewer nodes (`virtual_list`), boxes of a fixed size around what changes |
| `scene` | the display list and its difference from the last | fewer nodes changing their look at once |
| `fonts` | the system's fonts read for a character the application's own lack, once | `WindowOptions::system_fonts_at_start`, a font of your own in `WindowOptions::fonts` |
| `raster` | the CPU renderer | smaller repainted areas, no large blurs and shadows, a GPU renderer |
| `paint` | the window's renderer: pictures, glyphs and shaders sent the first time | smaller pictures; compare `ZELAZO_RENDERER` |
| `present` | the display, the compositor or the driver held the frame | not the application; compare `ZELAZO_RENDERER` |

Times depend on the machine, and a debug build is many times slower than a release one: judge a release build, and never make a test depend on them (a slow frame is a report, not a diagnostic).

### A whole session in a file

`--session FILE` (`ZELAZO_SESSION=FILE` for any application, `WindowOptions::session_file`, `window {"session": "FILE"}` and `null` to end it in one that runs) writes down everything the window did while somebody used it: a JSON line for each message with what `update` took for it, for each frame with what it was drawn for, and in full (`SlowFrame`) for each that took longer than a refresh of the display. When the window closes `FILE.txt` beside it says the slowest frames with their reasons, the messages by the time they cost, and what the frames were drawn for; `--session-summary FILE` prints the same for a session whose application was killed (and says it was cut off). Times are seconds since the start of the file, whose first line has the time of day.

The file holds the first 120 characters of every message as `Debug` shows it, so also what was typed: only its owner can read it, and whoever sends it on should know. A file already there is kept once as `FILE.old`, and at 256 MiB the session ends while the window goes on. It is not the message log of `record` and `replay`, which has the whole messages and can be played again.

### A window that stands still

A lock another thread holds or an endless loop in `update` or `view` keeps the window's thread for good, and the line about a slow frame would come only when the frame is done. So another thread watches, and logs while it lasts, after 2 s and again each time the wait has doubled:

```text
the window stands still: `update` for Load (Press of `open`) has not come back for 2 s; do the work in Task::run and take its result as a message, and wait there for no lock and no thread; `gdb -p 1234 -batch -ex bt` shows where it is
```

(`sudo gdb` where the kernel lets only root look into a running process, as Ubuntu does.)

A request over the control protocol is answered after 10 s with error -32010 and the same facts instead of waiting for good. The thread sleeps while the window rests and wakes once in 2 s at most while it works; `ZELAZO_SLOW_FRAME=0` leaves it out. Work outside of `update` and `view` (a canvas painted on the window's thread, a call into the graphics driver) is not watched. An application with a runtime of its own watches with `Runtime::monitor_work` and `WorkMonitor`.

### 3. What changed: `diff` after every input

After `input` call `diff`: you get sentences about what appeared, disappeared, moved and changed since the last `tree`/`diff` ("label \"Saved\" (banner): text \"Saving\" -> \"Saved\""). A scrolled list is one sentence, a replaced page two. An empty `diff` after a click means the message did not change the view: check `messages` in the `input` response (every message `update` received; empty: nothing heard the input) and the state in `update`.

The same between versions: `cargo run -p zelazo-test --example tree_diff -- old.json new.json` on trees saved with `--tree`. The port application keeps the trees of all screens as a reference point and after every change to a shared widget reads which screens moved and how (a change of the text line position: 58 of 72 screens, each with a list of labels shifted by 1 px).

Colors are in the tree too, when you ask for them: `tree` and `diff` with `paint: true` give for each node the `fill`, `border` and `ink` of that frame as `#rrggbb[aa]` (after theme, state and with a transition in progress). "The button does not react to hover" or "the focused field has the wrong line color" is checked with one question instead of a screenshot: `button "Login" (welcome-login): fill "#95ccff" -> "#a5d4ff"`. The color question also found, along the way, a state nobody had noticed in the screenshot (a text field lightened under the pointer, 15% white).

On the comparison server (data_storer) the same sentences stand next to every screen of the comparison of two versions: the tool sends a screen description (`<screen>.elements.json`) alongside the image, so a regression like "the button moved down by 2 px" or "the text disappeared" is read in words ("Screen description in data_storer" below).

A widget that looks wrong only in some state (a frame around a field while the finger is on it, a pressed button that grows out of its box, a disabled button that lights up under the pointer): `poses` in the protocol or `Harness::sweep_poses` in a test puts every interactive node through hover, press and keyboard focus and names the fault (`ring_after_pointer`, `paints_outside` with the part and both rectangles, `disabled_reacts`, `unseen_focus` when nothing in sight changes with the keyboard focus, `cut_ring` with the sides a clipping box or the window cuts off, new `diagnostics`) together with sentences of what changed (`button "Login" (welcome-login): fill "#95ccff" -> "#a5d4ff"`); with pictures it writes a sheet of every node in every state, so a wrong look is seen next to the right ones. `input` `pose` holds one node in one state for `tree {paint: true}` or a `screenshot`.

### 4. Time under control

The application clock stands still until a test moves it: `Harness::advance(ms)`, in the protocol `clock` with `advance_ms` or `wait` with `advance_ms`. Timers (`Task::after`), holds (`Hold`), tooltips and color transitions happen exactly then. One advance stops the clock at everything that comes due on the way, earliest first, as a window wakes for each: a timer set by the message of a timer fires within the same advance, so a clock ticking every second ticks three times in `advance(3000)` (before, the clock jumped and only the first tick came). A "sometimes does not work" bug usually stops being random once time is an input of the test. Data from threads and services enters one way (`Inbox`), so `wait` on a node pumps it until done or until `timeout_ms`.

**Something flickers.** A wrong frame is gone before anybody can ask for it, so ask first: `frames {"keep": 200}`, do what flickers (in the window by hand, or with `input`), then `frames`. `flickered` names the nodes that changed and within 200 ms went back on their own, next to the messages that caused the frame: usually a list emptied by "reload" and filled by its answer. `screenshot {"frame": N, "path": ...}` shows that frame, with `scene` it goes to `just replay`. What the user takes back (a hover) and a row that only passes by in a log are not named; a notice that flashes over something that changes too is only in `changed`. In a test: `Harness::keep_frames`, `kept_frames`, `kept_picture`. This finds what the application asked to draw; a frame the renderer drew wrong is section 6.

### 5. Reproducing a bug: `record` and `replay`

An application with `Server::with_replay` returns the message log (`record`), and `replay` plays it back in a fresh application. The log from a session where something went wrong is a ready regression test: effects (`Task`) are skipped, because their results are already in the log. Random input (`Harness::monkey(seed, steps)`, `tests/monkey.rs` in every example) finds panics and `E-APP-005`; the same seed gives the same steps, and the error prints the steps that led to it.

The state a test ended in, or failed in, without changing the test: `ZELAZO_TEST_SHOTS=<dir> cargo test ...` makes every `Harness` write its last frame and tree into `<dir>` when it is dropped (`<test name>.png` and `<test name>.tree.json`; a second harness of the same test gets `-2`, and a test that panicked still leaves its look). `Harness::leave_last_look(dir, stem)` writes the same at any moment of a test.

### 6. Pixels

Only when the tree matches and the image does not: `--png` of one screen (tens of ms, CPU renderer, identical on x86_64 and aarch64) and a comparison with the reference. Three tools over a plain PNG proved themselves in the port: the percentage of pixels over the tolerance with a heat map (reference, ours, difference side by side), the same crop enlarged 4 times (reference on the left, ours on the right) and the text ink rectangles in both images (first and last row with pixels other than the background): the last one immediately says "our text stands one pixel higher", which is visible neither in the percentage nor to the naked eye. A text shift of a pixel looks like doubled letters in the difference map, thinner text (a different coverage gamma) like an outline alone.

Text: zelazo puts glyph origins on whole pixels vertically and on quarter pixels across (`GLYPH_STEPS`), as egui does. Where a line still sits a pixel off against a reference, shift it with `Style::text_shift` and check size by size.

**A frame drawn wrong.** When a renderer paints something else than the reference (`screenshot {"source": "window"}` says so), or a frame costs too much to paint, save the frame and leave the application: `--png FILE --scene scene.json`, `screenshot {"scene": "scene.json"}` in the protocol (also of a live window) or `Harness::save_scene` in a test write its display list, readable JSON, with every picture it draws. `just replay` then works on the file alone:

- `just replay compare scene.json` draws it with the CPU renderer, wgpu and every level of OpenGL, without a window, and prints a line per check: `reference` (against the CPU frame), `regions` (some parts painted over another frame show what the whole frame shows there and leave the rest alone: a partial repaint) and `moved` (everything some whole pixels away gives the same pixels). For a check that fails the expected and drawn pictures and their difference go to `tmp/replay/`; the exit code is 1.
- `just replay shrink scene.json small.json` leaves out commands as long as a check still fails; what stays, usually one or two, with the keys of their nodes, is the bug report and the regression test.
- `just replay info`, `render` and `bench` list the commands, write a picture with one renderer and time a frame (the first and the ones after it, reading back included, with its quads and draw calls); `--renderer`, `--check` and `--scale` narrow any of them, `--font FILE` adds a font the application used, since text is saved as text.

A video frame is saved converted to RGBA, so a fault of the YUV conversion does not survive the saving. The same checks in a test are `zelazo_gpu::verify` (`examples/gallery/tests/renderers.rs` runs them on every page with every renderer).

### 7. The window

`--debug-overlay` (or `ZELAZO_DEBUG_OVERLAY=1`, in the protocol `window` with `debug_overlay`) shows the outlines of repainted regions, paint and present time, the time of each stage of the frame (`update`, `view`, `layout`, `scene`, `fonts` in the protocol only, `raster`) and the renderer counters (F12 toggles it in every window; its panel stands in the corner where it hides the least of the faults outlined); the same stage times are `stages` in the `window` method and in `stats.window`, and `Harness::stages` in a test, so a slow frame names its slow stage before any profiler is started (a view that takes milliseconds wants `memo`, a layout that does wants fewer nodes solved - see `kept`; `last_paint_us` far above `layout + scene + raster` is the renderer or the driver). The stages are measured where the frame is built, so they are also right for a frame built while a control request was answered, which `last_paint_us` does not count, and `update` and `view` hold every message taken and every view built since the frame before, which is before the paint began; a frame that is only shown again (the overlay, an uncovered window) has zeros; `--gui --control SOCKET` gives the same protocol on a live window (agent clicks and mouse at once). The switches that change the render path when the bug is visible only in the window (`ZELAZO_RENDERER`, `ZELAZO_RENDER_THREAD`, `ZELAZO_GL_API`, `ZELAZO_PARTIAL_PRESENT`) are in the table of environment variables below. `just test-window` runs real windows under Xvfb.

**A window that draws when it should not.** Every frame knows what it was drawn for (`FrameCauses` of `zelazo-test`): the reasons (`pointer`, `keyboard`, `scroll`, `message`, `view`, `transition`, `glide`, `spring`, `caret`, `media`, `settings`, `window`, `system`, `clock`), the messages the application took since the frame before by name and source (`Tick` of a `timer`, `Editor.Typed` of an `event`; never what they carry) and the keys of the nodes on their way. `python3 -I tools/frame_pacing.py --run target/release/app -- --ms 3000` leaves a window alone for three seconds and counts the causes of what it drew (`drawn for: transition loading 180, message Tick (timer) 3`); the same is `causes` in the `frames` of the `window` method, per frame and counted, the end of a `WindowOptions::frame_summary` line in a log, a line of the overlay, `causes` in `stats` and `Harness::frame_causes` in a test. A cause that changed no pixel is left out, unless something began to move.

**A frame that builds the view more than once.** `views` in `stats` (`FrameStats::views` in a test) counts the views built since the frame before by what they were for: `state` (a message, the theme, the window), `pointer` (what the view asked about the pointer is another now, such as the row under it), `hint` (a tooltip came or went) and, each a second build of the whole view, `size` (a node came out of the layout in another size than the view read), `scroll` (a node was moved and the view reads its offset, or `Element::scroll_to` moved it), `focus` (the focus or the caret came to, left or moved in a node the view asked about, any node with `ViewCx::focused`), `field`, `visible` (an `on_visible` handler sent a message), `scroll_place`, `kept_rows`, `picture`, `keyboard`, `palette`; with the key of the node where one is to blame. One `size` or `scroll` in a frame that resized or scrolled something is how it works; the same one in every frame is a view that reads a size it changes itself, or a `scroll_to` whose request number or place changes each time.

Every window reports when it opens: build (debug or release), system, CPU, the environment variables that steer windowing and graphics, every graphics backend tried with its error, the one used and what draws. With a `log` logger installed (`log::max_level()` above `Off`) the lines go to it under target `zelazo` (info, warn when the window failed), so they end up in the application's log files; without one they go to stderr prefixed `[zelazo]`; `WindowOptions::startup_report` hands them to a function of the application instead (a logger that keeps only the application's own info lines drops target `zelazo`). When no graphics adapter can be used, or the one found is known to leave the window blank (Vivante GL, `EXTERNAL_DEPS.md` wgpu), `Renderer::Auto` draws with the CPU renderer and the `drawing:` line says why; `ZELAZO_RENDERER=gpu` fails or uses the adapter anyway. The report also gives the size the window asked for and the size it got; a fixed or borderless window that ends up another size (at start or on a later resize) logs a warning with the difference, since its fixed layout is then cut or padded. On Wayland the shell asks again for the size of such a window right after creating it, because winit fits the first size into the work area less the title bar (`EXTERNAL_DEPS.md` winit). `ZELAZO_QUIET=1` silences them.


## Every switch

### Ways to run an application

Every application started through `zelazo_shell` (`run_app`) takes the same options; none of them except `--gui` needs a window or an X server.

| option | what it gives |
|---|---|
| `--png FILE` | one frame of the CPU reference renderer, identical on x86_64 and aarch64; tens of milliseconds |
| `--png FILE --tree FILE.json` | the same frame with its tree (`tree.json`: key, role, name, text, state, rectangle, layer of every node) |
| `--png FILE --stats FILE.json` | also the frame's numbers (`stats.json`: nodes, commands, glyphs, solved and placed nodes, diagnostics) |
| `--png FILE --scene FILE.json` | also the frame's display list with the pictures it draws, for `just replay` ("A frame drawn wrong" below) |
| `--png FILE --poses STEM` | also `STEM.png` (a row per interactive node: at rest, hovered, pressed, focused) and `STEM.json` (what each pose changed and its faults); the faults are printed too |
| `--lint desktop\|phone` (alone or with `--png FILE`) | what a user cannot read or reach on that screen, and the diagnostics, one finding to a line, exit 1 when there is a fault ("What a user cannot read or reach" above) |
| `--png FILE --tape FILE.json [--tape-input JSON] [--tape-ms N] [--tape-strip FILE.png]` | also the animation as numbers after an input of the protocol (or what the screen does by itself): every moving node's place and colors each 16 ms for N ms (1000 by default), and with `--tape-strip` the moving part of the screen at each moment it changed, side by side; compared by `tape_diff` ("Animations" below) |
| `--stdio` | the control protocol (JSON-RPC, one request a line) on stdin and stdout |
| `--headless --control SOCKET` | the same on a socket, without a window: the application lives on between the calls of a shell |
| `--ask SOCKET METHOD [JSON]...` | the client for that socket, or for a window's: requests in order, answers as text |
| `--mcp` | the same operations as MCP tools |
| `--gui --control SOCKET` | a real window that also answers the protocol on a Unix socket, or on a loopback TCP port given as `127.0.0.1:PORT` (Windows has no Unix sockets; port 0 takes a free one and prints `control: 127.0.0.1:N` on stderr): mouse and agent at once |
| `--debug-overlay` | the window with the overlay on from the start (F12 toggles it in any window) |
| `--still` | the window opens still (`ViewCx::still`): spinning lines and whatever the application animates by itself stand at their first frame, motions answering input still run; a `--png` picture is always still, its `--tape` is not (recording what moves is its point) |
| `--session FILE`, `--session-summary FILE` | the window writes its messages and frames into the file; what such a file says, without a window ("A whole session in a file") |
| `--theme NAME` | another theme of the application (`system` follows the desktop scheme, `system-accent` also its accent color) |
| `--window WxH`, `--window-mode fixed\|borderless\|fullscreen`, `--unscaled` | size and kind of the window; `--unscaled` ignores the display's scale (a device with a fixed layout) |

An application adds its own on top; the one worth copying is `--screen <id>` (a registry of screen states, `docs/BEST_PRACTICES.md`), because every tool below then works on any state of the application without clicking to it.

### Environment variables

| variable | effect | reach for it when |
|---|---|---|
| `ZELAZO_LAYOUT_MEMORY=0` | every frame is laid out and built from scratch, nothing is kept from the frame before | a frame looks stale: if the symptom goes away, it is a bug of the frame memory in the framework (report it with `record`) |
| `ZELAZO_CHECK_MEMORY=1` | a window compares every frame with one laid out and built from scratch, as every harness frame in tests does: a difference is `E-APP-005` in the frame's diagnostics and a warning in the log, once per message (`WindowOptions::check_memory`); the view is checked too (`W-APP-007`, `W-APP-009`, `W-APP-010`); costs a frame from scratch and a second view each time | a frame in a window looks stale and no test reproduces it: leave it on while clicking through, then send the message log (`record`) |
| `ZELAZO_RENDERER=cpu\|cpu-gl\|gpu\|wgpu\|glow` | what draws the window: the CPU reference frame (through the window's pixel buffer, or with `cpu-gl` as an OpenGL texture), wgpu, or OpenGL through glow | a bug shows only in the window: the first split is CPU against GPU, the second wgpu against glow; `cpu-gl` against `cpu` splits the raster from the way to the screen |
| `ZELAZO_GL_API=gles3\|gl\|gles2` | the glow path draws at that level of OpenGL only (by default it tries them in that order, on Windows `gl` first) | reproducing on a desktop what a device with OpenGL ES 2.0 draws |
| `ZELAZO_DMABUF=whole` | the glow path imports a decoder's DMA-BUF frames whole first (one external image the driver converts, `samplerExternalOES`) and plane by plane only where that fails | a hardware decoder's frames look wrong or are copied through RAM on a device: compare the two ways the driver offers (`stats.window.imported_frames`) |
| `ZELAZO_PARTIAL_PRESENT=0` | the glow path copies and swaps whole frames instead of the damaged rectangles (always so on Windows: WGL has neither damage nor buffer age) | stale rectangles on screen: a driver that misreports the age of its buffers |
| `ZELAZO_GL_PROGRAM_CACHE=0\|<dir>` | the glow path compiles every program (`0` or `off`) or keeps the linked ones in `<dir>` instead of `~/.cache/zelazo/gl-programs`, on Windows `%LOCALAPPDATA%\zelazo\gl-programs` (`WindowOptions::gl_program_cache`) | a driver suspected of loading a stale binary; a device where only `/tmp` may be written |
| `ZELAZO_GL_ROBUST=0` | the glow path makes a plain context, which does not tell that the GPU was reset (the startup report says `GPU resets: told` or `not told`) | the cost of a robust context on a weak GPU; a driver suspected of a broken one |
| `ZELAZO_RENDER_THREAD=0` | paint and present on the window's thread | a bug that may be a race between the window and the render thread |
| `ZELAZO_FAIL_FRAME=3,2` | the first renderer of every window fails on its third frame (wgpu loses its device), the one that takes over on its second, and so on | what an application makes of a lost graphics card: its decoders get a new `RenderDevice`, the window another renderer |
| `ZELAZO_DEBUG_OVERLAY=1` | the overlay from the start | as `--debug-overlay` |
| `ZELAZO_CARET_BLINK=0` | the caret is steady (`WindowOptions::caret_blink: CaretBlink::Steady` in code) | comparing the window's pixels with a screenshot |
| `ZELAZO_MIDDLE_SCROLL=1` or `0` | a press of the middle button scrolls, or does not, whatever the system (`WindowOptions::middle_scroll`) | trying on Linux what users of Windows have |
| `ZELAZO_CLOCK=frozen` | the application's clock stands from the first frame; only requests move it (`clock`, `wait`, an input with a time), `window {"clock_frozen": false}` lets it run | pictures of a window taken by a script right after it starts |
| `ZELAZO_GPU_TIME=1` | the GPU time of every frame in `window` and `stats.window`, not only of frames with the debug overlay | whether a screen is GPU-bound, from a script; costs CPU on some drivers (Vivante) |
| `ZELAZO_STILL=1` | as `--still`; `window {"still": false}` lets it move again | pictures of a live window with a spinner or a clock on screen; with `ZELAZO_CLOCK=frozen` also timers and transitions stand |
| `ZELAZO_HIGH_CONTRAST=1` / `0` | an application that follows the system's theme shows its theme of high contrast (or not) whatever the system says; `window {"high_contrast": true}` and `Harness::set_high_contrast` do the same | a screen as a user of high contrast has it |
| `ZELAZO_REDUCED_MOTION=1` / `0` | every motion token of the theme jumps (or moves) whatever the system says; `window {"reduced_motion": true}` and `Harness::set_reduced_motion` do the same | a window that must not animate for a user, or to see a screen without its transitions |
| `ZELAZO_TEXT_SCALE=1.25` | every `type.*` token of the theme that much larger (0.5 to 3) whatever the system says, in a window and in a run without one (`--png`, `--lint`, `--explore`, `--film`, `--stdio`); `window {"text_scale": 1.25}` and `Harness::set_text_scale` do the same | a screen at a user's larger text, to find labels that are cut or overflow |
| `ZELAZO_DIRECTION=rtl` | the views of every window run from the right where they do not name a direction themselves, as `Harness::set_direction` and `window {"direction": "rtl"}` do; in a window and in a run without one (`--png`, `--lint`, `--explore`, `--film`, `--stdio`) | what a screen written for one direction looks like in the other, without a translation: a row that names `FlexDirection::Row` itself, a margin at one side, and an icon that points the wrong way stay behind |
| `ZELAZO_FONTS=path:path` | adds font files, or every font of a directory, to the text engine of the window and of a run without one (`--png`, `--lint`, `--explore`, `--film`, `--stdio`), before the system's fonts | a glyph is missing on a machine without the system font; trying a font without a rebuild |
| `ZELAZO_SYSTEM_FONTS=0\|1` | `0`: the window uses only the bundled fonts, as tests and screenshots do; `1`: it scans the system's fonts when it opens instead of when a text first lacks a character | the window and the screenshot disagree about a glyph; a hitch on the frame that first shows such a text |
| `ZELAZO_ACCESSIBILITY=0` | no AccessKit adapter: no connection to the accessibility bus (`WindowOptions::no_accessibility`) | how much memory or startup the accessibility adapter costs on a device; a hang or error that may come from the D-Bus side |
| `ZELAZO_GL_MERGE=0` | glow on OpenGL ES 2.0 draws a call per run of one class as the quads lie, instead of drawing runs that nothing between them overlaps in one call through an index buffer | a wrong picture on OpenGL ES 2.0 that may come from the order of draw calls |
| `ZELAZO_MAX_FPS=N` | the window shows at most N frames a second (`WindowOptions::max_frame_rate`); without it a frame still waits nine tenths of the monitor's refresh interval after the one before (a present that does not wait for the display, as the CPU renderer's on Windows, drew 800 frames a second); `0` lifts both | how much CPU fewer frames save on a device; whether a stutter comes from the frame rate |
| `ZELAZO_CPU_VIDEO=nearest\|bilinear` | the CPU renderer of a window scales video frames by nearest pixels or bilinearly (the reference; `WindowOptions::cpu_video_nearest`) | a video on the `cpu` or `cpu-gl` path that is too slow, or looks blocky |
| `ZELAZO_CPU_SIMD=fastest\|reference` | the CPU renderer of a window rasterizes with the best SIMD level of the machine (AVX2, AVX-512, NEON) or the reference level that gives the same bytes everywhere (`WindowOptions::cpu_simd_fastest`; `EXTERNAL_DEPS.md` vello_cpu) | a window on the `cpu` path that is too slow and compares no pixels |
| `ZELAZO_PLATFORM=memory\|system` | a clipboard of this process only, or the desktop's; wins over `WindowOptions::platform`, whose default `PlatformKind::Auto` already keeps a window started with `--gui --stdio` in memory | an agent drives a window over a socket on a desktop somebody uses; checking the system clipboard from a window an agent started on stdio |
| `ZELAZO_CONTROL=SOCKET` | the window serves the control protocol on this Unix socket (or loopback port, `127.0.0.1:PORT`) when its options chose none (`WindowOptions::control`) | driving and reading any application's window (`tree`, `screenshot`, `input`), also one without a `--control` option, e.g. an application built on a library's example |
| `ZELAZO_TRACE_INPUT=1` | every finger event on stderr with what is hovered, pressed and scrolled after it (`WindowOptions::trace_input`) | a touch screen where a press or a scroll goes to the wrong place |
| `ZELAZO_OWN_DECORATIONS=1` / `0` | an application with `WindowOptions::own_decorations` draws its title bar and borders everywhere, or never | seeing on any desktop what its window looks like under GNOME or weston |
| `ZELAZO_SLOW_FRAME=ms` / `0` | every frame that held the window for longer is logged with its reason, or none; without it only those with more than 250 ms of work, seldom | a stutter: "Why a frame is slow" |
| `ZELAZO_SESSION=FILE` | the window writes its messages and frames into the file, as `--session` | a stutter only somebody else sees: "A whole session in a file" |
| `ZELAZO_QUIET=1` | no startup report and nothing about slow or wasted frames | |
| `ZELAZO_MESSAGE_LOG=1` / `0` | a window keeps the replayable message log (`log`, `record`) or drops it; by default only a window with a control socket keeps it, since the log holds every message for good (`Runtime::keep_log`) | a window without `--control` whose messages you want to record |
| `ZELAZO_TEST_SHOTS=DIR` | every `Harness` of a test writes its last frame and tree into `DIR` when it is dropped, also in a test that failed | seeing the state a test ended in without changing the test |
| `ZELAZO_GPU_SOFTWARE=1` | wgpu takes only a software adapter: WARP (Microsoft Basic Render Driver) under DirectX 12, lavapipe or llvmpipe elsewhere; the window's plan keeps only its last try, and the tests of `zelazo-gpu` compare on it | what a remote desktop or a virtual machine without a GPU shows, a broken driver ruled out; `the_software_switch_gives_a_software_adapter` checks the adapter's kind |
| `ZELAZO_NO_GPU=1` | the tests of `zelazo-gpu` that need a graphics adapter pass without running | a machine with no adapter at all (a software one is enough otherwise) |
| `ZELAZO_KEEP_SHOTS=1` | some renderer tests leave their frames in `tmp/` | looking at what a GPU test compared |
| `UPDATE_GOLDEN=1` | golden screenshots of the framework's tests and stored animation tapes (`Tape::check_stored`) are written instead of compared | only deliberately, and after looking at the PNG |
| `DATA_STORER=host:port` | where `just screens` uploads | |

The startup report of every window (build, system, CPU, the variables above that are set, every graphics backend tried with its error, the one used, what draws and why) is the first thing to read when the window misbehaves on a machine; it goes to the `log` crate under target `zelazo`, or to `WindowOptions::startup_report`. The way the clipboard goes follows it when something is first copied or pasted (`clipboard: X11 through XWayland, ...`): it is connected to only then.

A producer whose frames are never drawn is found with `Videos::stats()` and `Videos::unseen(source)` polled from a thread (`onvif_manager/gui/src/debug.rs` is an example).

### The protocol, by question

| question | method |
|---|---|
| what is on the screen | `tree` (filters `within`, `interactive`, `text`, `visible` (not hidden), `on_screen` (not hidden and not scrolled or pushed out of the window); `paint: true` adds the colors of that frame); a node is named by key, by index, by point or by what the user sees (`{"find": {"text": ...}}`) |
| what changed since I last looked | `diff` (sentences; `paint: true` for colors) |
| what does the framework complain about | `diagnostics` |
| what can a user not read or reach here | `lints` (`rules`: `desktop` or `phone`; `advice: true`) |
| why does it stutter | `slow_frames` (`anew: true` first, then do it, then ask); every message and frame in a file: `window` with `session` |
| what did the frame cost | `stats` (nodes, commands, damage, `kept`: how much was taken from the frame before), in a window `window` (frames presented, bytes sent, paint and present time, `stages`: microseconds of view, layout, scene and CPU raster of the last frame, renderer and backend) |
| what does it look like | `screenshot` (the CPU reference frame, without the overlay; `path` writes a file; `scene` also saves the frame for `just replay`) |
| did the GPU draw that | `screenshot {"source": "window"}` in a window: the frame its renderer drew, read back from the graphics card, with `reference: {differing_pixels, visible_pixels, max_delta}` against the reference frame of the same moment |
| do it | `input` (click, type, key, hover, drag, swipe, scroll, `pose`: hold one node hovered, pressed or focused) |
| what does every widget look like in every pointer state | `poses` (every interactive node hovered, pressed and focused, with the faults named and a sheet of pictures) |
| what happens over time | `clock` (advance the application's clock), `wait` (for a node, for its disappearance, or `still: true` until nothing moves), `sample` (the tape of an animation in one call; `tape: true` adds it as numbers, to compare two runs with `Tape::compare`) |
| what was that flicker | `frames` (`keep` first; then which nodes changed and went back, and why), `screenshot` with `frame` |
| try a change without rebuilding | `set` (a theme, a token, a patch of one node's style or layout) |
| how did it get here | `log`, `record` and `replay` (the message log is a ready regression test) |
| the window itself | `window` (`debug_overlay`, `caret_blink`, `clock_frozen`, `wheel`, `close`) |

In a test the same operations are methods of `zelazo_test::Harness`: `tree`, `tree_painted`, `stats`, `stages`, `assert_clean`, `advance`, `look_at(key, Pose::Pressed)`, `sweep_poses`, `monkey(seed, steps)`, `leave_last_look(dir, stem)`.

### In the window

The debug overlay and how to read its stages are in "The window" above (section 7). It also shows the GPU time of a frame where the GPU can measure it (`gpu 1.02 ms  slowest gpu 6.84 ms`).

Whether the GPU itself is the limit is `last_gpu_us` against the frame interval: `window` (or `stats.window`) gives both. The GPU is timed only in frames that show the debug overlay, or in every frame with `ZELAZO_GPU_TIME=1`; otherwise `last_gpu_us` stays `null`, because a time query is not free everywhere (on the i.MX6's Vivante driver timing every frame took a scrolled list from 43% to 72% of a core). The GPU time covers the commands of one frame (the display list drawn into the frame texture, its copy to the window, the overlay) between two timestamps the GPU writes, read back a frame or more later, so it never makes a frame wait; a GPU that cannot time (no `TIMESTAMP_QUERY` in wgpu, no OpenGL 3.3, `GL_EXT_disjoint_timer_query` or `GL_EXT_timer_query` under glow; the startup report of a glow window ends with `GPU time: ...`) reports `null`. On the i.MX6 (Vivante GC2000+, `GL_EXT_timer_query`) the settings example reports 1-4 ms of GPU time per frame with the overlay toggled, against paint times of 0.1-4 ms. A frame interval of 33 ms with `last_paint_us` at 5 ms and `last_gpu_us` at 30 ms is a GPU-bound screen (fill rate, a full-screen copy, a video conversion); with `last_gpu_us` at 2 ms the time goes elsewhere (the present, the compositor, vsync).

## Keeping a screen from changing unnoticed

### The rule

A regression check is only as good as its reference is reproducible and its coverage is complete. So two things come before any comparing: every screenshot must come out the same twice, and there must be a screenshot of every widget in every state it can be in. The rest is tooling.

### 1. Make every screenshot reproducible

Everything that depends on time, on the machine or on the outside world has to stand still while a reference is taken. What zelazo freezes by itself, and what the application has to:

| what moves | who freezes it | how |
|---|---|---|
| the application clock (timers, `Task::after`, holds, tooltips, style transitions, glides after a flick) | zelazo | headless (`--png`, `--stdio`, tests) the clock stands at 0 and moves only by `advance` / `clock` / `wait`; in a window `window {"clock_frozen": true}` stops it following the wall, and `false` lets it run on from where it stood |
| the text caret | zelazo | headless it is always drawn; in a window `ZELAZO_CARET_BLINK=0` or `window {"caret_blink": false}`, and every protocol request restarts the blink so a `screenshot` never catches the off half |
| a transition in progress (hover color fading in) | zelazo | `wait {"still": true}` advances the clock until no transition and no glide runs (`Harness::wait_still` in a test); a screenshot right after an `input` is the first frame of the transition, not its end, and a popup opened after a frame was shown starts invisible |
| fonts | zelazo | headless only the bundled fonts are used; in a window `ZELAZO_SYSTEM_FONTS=0` (`system_fonts` in `window` says whether the system's are in use) |
| the renderer | zelazo | `--png` and `screenshot` are always the CPU reference renderer, bit for bit the same on every machine and architecture; a GPU frame is never a reference |
| the debug overlay | zelazo | never part of a screenshot |
| spinners, busy indicators, progress the application animates itself | the application | drive them from the application clock (messages from `Task::after`, `ViewCx::appearing`), never from the wall clock or a frame counter; give the application a "still" switch that holds them at phase 0 for `--screen` |
| time of day, dates, "3 minutes ago", random ids, generated names | the application | a fixed "today" and a fixed seed in the screenshot mode |
| data from services, disks, network, devices | the application | a fixed reference device behind the service traits (`docs/BEST_PRACTICES.md`); a screenshot waits until the backend answered what the screen asked for when it was set up |
| the pointer and the focus | the test | a screenshot states where the pointer is and what has the focus; leave neither where the last step happened to put it |
| window size, scale, theme, language | the test | each is part of the screen's name (`settings_dark_150`), never the machine's default |

Then check that it worked instead of believing it: render every screen twice and once more a few hundred milliseconds of the clock later, and fail on any difference. `tools/visual/compare_visuals.py` renders the "after" side twice and tags a screen that differs `unstable`; the device port has a test that shows every id of its registry twice and again 370 ms later (`still.rs`), and it found the screens whose own clock went past the still switch. An unstable screen is a bug of the screenshot mode: fix it, do not raise the tolerance.

### 2. Have a screen for every widget in every state

Bugs of appearance hide in states nobody looks at: the disabled variant of a button in the light theme, the error line of a field at 150% scale. The remedy is a gallery inside the application (the device port calls it the States tab) that is itself a set of screenshot ids:

- every widget the application has, one page per kind (buttons, fields, selection, lists and cards, dialogs, navigation, on-screen keyboard);
- every state of each: at rest, hovered, pressed, focused from the keyboard, disabled, checked or selected, in error with its message, read only, empty, with a placeholder, with text, with text selected, with an overflowing text, open (a dropdown, a wheel, a menu), loading;
- every theme, and every scale and language the product ships in;
- states of whole screens as ids of the registry: empty list, one row, a thousand rows, loading, failed, a dialog open over it.

How to put a widget into a state without a pointer: `Style::shown_as(Shown::Hovered | Shown::Pressed | Shown::Focused)` paints a node the way the pointer or the keyboard focus would, by the same path, so a page can show the hovered and pressed look of every button side by side (`ElementExt::shown_as` of `zelazo-widgets` does it for every node of a widget that hears the pointer; the `States` page of `examples/gallery` is built that way); `disabled`, `checked`, error and read-only are ordinary state of the node; focus and a selection are set by the screen's setup (`Task::focus`, keys); an open popup is state of the page. For a state the gallery does not hold, `input` with `pose` (or `Harness::look_at`) holds any node hovered, pressed or focused for a `screenshot`.

The pointer states of every screen, not only of the gallery, are covered by `Harness::sweep_poses` (protocol `poses`): it puts every interactive node of a screen through hover, press and keyboard focus, undoes each, and names what is wrong (a focus ring after a press, paint outside the node's box, a disabled node that reacts, a diagnostic only in that state). Run it over every id of the registry in a test.

A new widget or a new state is not done until it is on a gallery page and in the list of screens.

### 3. Compare

- Two revisions of the same code: `just compare_screens REF [REF2]` reports locally, `just screens` sends both to data_storer ("Two versions of the same code" below). Run it before merging anything that touches a shared widget, the theme, text or layout.
- Against the original in another toolkit or a design export: "External reference" below, with the thresholds that worked.
- Between revisions of the same renderer the tolerance is zero: the CPU renderer is deterministic, so one differing pixel is a change to explain.

### 4. Compare the tree and the numbers too

Pixels say that a screen changed, the tree says what changed, the numbers say what it costs.

- Keep `tree.json` of every screen as a baseline (`--tree`); `cargo run -p zelazo-test --example tree_diff -- old.json new.json` and the `structure.md` of `just compare_screens` say in sentences which nodes appeared, moved or changed text or state. A change that moves no pixel (an accessibility name, a key, the order of nodes, a state) is visible only here.
- `stats.json` is deterministic where it counts and not where it times: assert the counts exactly (`nodes`, commands, `kept.changed_nodes`, `kept.solved_nodes`, `kept.placed_nodes`, damage regions, `draw_calls` in a window, zero frames presented while idle), and give the times (`stages`, `last_paint_us`) a budget, never an equality.
- Diagnostics are part of the reference: a test that shows every id of the registry and calls `assert_clean` catches an overflow, a missing token or a missing glyph on the day it appears.

### 5. Compare animations

A picture shows one moment, so a transition that got longer, eases otherwise, ends elsewhere, no longer runs or stutters passes every screenshot. Each of these has its own tool, from the cheapest:

- **As a tape**: every node that moves, at each moment of the application clock, from a test (`Harness::tape`, kept beside it by `Tape::check_stored`), from the command line of any application (`--tape`) or over the protocol (`sample`), compared in sentences ("Animations" below).
- **Across all screens of two revisions.** `tapes` of an entry in `tools/visual/screens.json` make `just compare_screens` and `just screens` record and compare a tape and a picture strip per screen ("Two versions of the same code" below).
- **In a real window, how smoothly it runs.** The harness proves what is drawn at each moment, not that the window kept up: `python3 -I tools/frame_pacing.py --run target/release/gallery -- --input '{"action":"click","target":{"key":"toggle"}}' --ms 600 --repeat 5` (or `--socket PATH` of a window already open with `--control`) asks the window for every frame it presented while the animation ran (`window` with `frames: true`) and names the late ones with where their time went; its exit code is 1 when a frame was late, `--json FILE` keeps the records. Under Xvfb the gallery switch shows 8 frames 16 ms apart; a `screenshot` request in the middle of the animation shows as `late at 56 ms: 28.5 ms after the one before (view 0.0, layout 0.1, scene 0.1, raster 0.0, paint 0.6, present 1.4)`, small stages meaning the time went outside the frame. On a device copy the script and the binary built for it (section 9) and run it there: `XDG_RUNTIME_DIR=/run/user/0 WAYLAND_DISPLAY=wayland-0 python3 /tmp/frame_pacing.py --run /tmp/gallery --window-mode fullscreen -- --input '{"action":"click","target":{"key":"toggle"}}' --repeat 5`. On the i.MX6 (weston fbdev with g2d) the switch gets 5 frames 30 ms apart on `glow` and `cpu-gl`, none late in 5 repeats, while a frame takes 1.5 ms to build and 1 ms (`glow`) or 5 ms (`cpu-gl`) to paint: there the compositor's frame callbacks pace every window at about 33 a second, so building the next frame during the paint (`docs/TODO.md`, Performance) would not make this animation smoother.

### 6. Compare every renderer with the reference

A screenshot is the CPU frame, so it says nothing about what a GPU put on the screen. Levels of checking that it is the same picture:

- the framework's own tests draw every kind of command on wgpu and at every level of glow and compare with the CPU frame (`cargo test -p zelazo-gpu`), and every page of the gallery whole, in parts and moved (`examples/gallery/tests/renderers.rs`, by `zelazo_gpu::verify`);
- `just test-window` runs real windows under Xvfb on each render path and compares what the X server shows with the reference frame after every step;
- `just test-mutter` runs windows under a private headless GNOME mutter, whose monitor scale it changes (whole and fractional) and whose monitor under a drawing window it turns off, whose window manager minimizes them and tries to maximize windows of fixed size, and compares the window's own picture with the reference at every scale;
- in any window, `screenshot {"source": "window"}` reads back the frame the renderer drew and answers how far it is from the reference (`reference.visible_pixels` is the number to watch: 0 on a healthy path, glyph edges give `max_delta` up to a quarter of full coverage). It needs nothing but the control socket, so it also works on a device; what it cannot see is the last step, the copy of that frame to the screen (partial present, buffer age), which only a grab of the screen shows;
- on the target machine, grab the real screen (`import -window root` under X, `fbgrab` on a framebuffer device) and compare it with `screenshot` of the same moment, once per render path (`ZELAZO_RENDERER`, `ZELAZO_GL_API`, `ZELAZO_PARTIAL_PRESENT=0`). A device application can do this in one command: for each path it records what drew, the difference between the screen and the reference, the time of a frame and its stages, and frames a second and CPU of a moving screen. Glyph edges may differ by a few levels between a GPU and the CPU; anything else is a renderer bug to report with the startup report.
- what each render path costs on the target machine: run the app on every path and scenario in interleaved repeats and record frames a second, CPU of the app, of the compositor and of the system, the damage of each commit and the time to the first frame (`WAYLAND_DEBUG=client` measures every toolkit the same way); drive the app meanwhile through the control socket (scrolling, a recorded feed).

### 7. Tests that catch whole classes

| test | catches |
|---|---|
| every id of the registry, `assert_clean` | diagnostics in any state, an unnamed clickable node |
| every id twice and after a while | a screenshot that is not reproducible |
| `sweep_poses` over every id | a look that is wrong only hovered, pressed or focused |
| `tree().deaf_tab_stops()` over every id is empty | a Tab stop no key does anything on (it hears only the pointer or a drag); `examples/gallery/tests/gallery/main.rs` `every_tab_stop_of_every_page_hears_the_keyboard` |
| `monkey(seed, steps)` | a panic, an incremental frame that differs from one made from scratch (`E-APP-005`, checked on every harness frame) |
| `explore(&Explore::new(seed))` (`tests/explore.rs` in every example) | the same on controls a user can reach (shown, enabled, not covered, not `destructive`, not in `deny`), plus a focus on a hidden or disabled node, a modal with no way out, a never-working control, a check box, slider or field whose new value `update` forgets to store (`stuck_value`), a control whose key changes with what it shows and so loses the focus (`unstable_key`; all three warnings) and the application's own check (`explore_checked`); with `Explore::design(DesignFor::Desktop)` (or `Phone`, `--explore-design`) also the design lints after every step, as warnings, so text that cannot be read only under the pointer, pressed or in an open menu is found without posing it; `report.write(dir)` leaves `report.md` (problems, the steps before the first error, controls never hit), `steps.jsonl` and the tree and picture around the error; `shrink(build, &plan, &report.actions(), &error)` cuts the run to the steps the error needs and `harness.replay(&steps, &plan)` turns them into a regression test (`--explore-shrink` writes `shrunk.json` and that test) |
| `design_lints(&DesignRules::desktop())`, `::phone()`, `.with_contrast(4.5)`, `.with_advice()` over every id is empty | what a user cannot read or use, on a new screen, theme, window size or translation: "What a user cannot read or reach" below |
| drags from every scrolling box in four directions | content that moves where it must not |
| every id under an open dialog or popup | a node under a modal that still reacts |
| a recorded message log replayed (`record`, `replay`) | the bug it was recorded for, forever |

### 8. When a difference appears

1. Is it stable? Render the screen twice. If the two differ, something from the table in step 1 is not frozen; fix that first.
2. Read the tree difference before opening any picture. A sentence ("label moved by (0, +2)", "text changed", "node disappeared") usually names the cause; when one shared widget changed, the list of screens it moved is the review.
3. The tree is the same and the pixels are not: it is drawing. Look at the three-part picture, then an enlarged crop; for text, compare the ink rectangles (first and last row and column that differ from the background) to tell a shift of a pixel from a change of weight.
4. Intended? Then refresh the reference deliberately, after looking at the new picture, in a commit that says why. Never refresh references in bulk to make a check pass.
5. Only in the window: switch the render path (`ZELAZO_RENDERER=cpu`, then `glow`, then `ZELAZO_RENDER_THREAD=0`, `ZELAZO_PARTIAL_PRESENT=0`), turn the overlay on and read what is repainted.
6. Only on one machine: the startup report and `window` (`backend`, `renderer`, `system_fonts`, scale and size asked against got).
7. Suspecting the framework: `ZELAZO_LAYOUT_MEMORY=0`; if that cures it, send the message log (`record`) and the screen id.
8. Only when several tests run together (`E-APP-005` or a missing image in a test that passes alone): two harnesses share something. The tests of one file run in parallel in one process, so a store an application keeps in a `static` (`SharedAssets` with decoded pictures, a cache) is shared by every harness in it; whatever a window writes there needs a name of its own per window. Run the file a few times whole and a few times one test at a time to tell.

### 9. The window on the device

The X server of `just test-window` is not the device's compositor. A check run on the device itself runs the gallery fullscreen under the device's own Wayland compositor and checks what only it decides: the window gets the output's size, its own picture (read back from the GPU) has that size, taps arrive, an idle window presents nothing and a close ends the process. Its output on the i.MX6:

```
ok     the first frame came (OpenGL ES 3.0 renderer on OpenGL ES 3.1 V6.4.11.p4.1190909 on Vivante GC2000+ (Vivante Corporation), through EGL, gpu)
ok     fullscreen at the output's 1024x1280
ok     the window's own picture is 1024x1280 with 157 colors in its top rows
ok     a tap flips the switch, and the window presents it
ok     a tap on a tab opens its page
ok     an idle window presents nothing (0 frames in 2 s)
ok     `window {close: true}` ends the process with 0
wayland e2e passed
```

### 10. When a device got slower

The frames a second can stay the same while the CPU behind them grows: on the i.MX6 a list scrolled at 34.5 frames a second whether the app took 28% or 74% of a core. So a device is compared by the CPU of the app, of the compositor and the damage of each commit, interleaved, never by eye; and once a build is slower than an older one, bisect the history: build each commit (with `git archive` of the framework replacing the one the application builds against, every file touched, or cargo keeps the last build), deploy it, run the same scenario a few times and halve the range by the median of the metric, passing over commits that do not build. A second regression hiding behind a first one already fixed is found with the fix applied as a patch to every commit it applies to.

Then the culprit's diff, or a profile on the device (`perf record -F 499 -g -p PID` works on the i.MX6; the flat report is the useful part, the call graphs need frame pointers) of the commit before and the commit itself. What was found this way: GPU time queries on Vivante in every frame (43% -> 72% of a core, so they are made only with the overlay or `ZELAZO_GPU_TIME=1`), and the wheel applied at every event instead of summed per frame (29% -> 39%). Build the application the way it ships (the port's `just device-build` adds NEON); without the flags every number is another.

## The agent path

How an agent (a model driving tools) works with a zelazo application: it starts it without a window, reads the screen as data, drives it and checks the effects. Method details: `docs/PROTOCOL.md`; comparing screens: the parts around this one.

### Ways to start

| goal | command | notes |
|---|---|---|
| one screenshot | `app --png file.png [--tree file.json]` | tens of ms, no window and no Xvfb; the PNG is viewed with an image-reading tool |
| talking to a live application from a shell, a command at a time | `app --headless --control /tmp/app.sock &`, then `app --ask /tmp/app.sock tree '{"outline": true}'` | without a window, the clock is controlled; several requests in one call run in order (`--ask SOCKET input '{...}' diff`) |
| talking to a live application over one pipe | `app --stdio` (JSON-RPC, one line per message) or `--mcp` (`zelazo_*` tools) | the application runs without a window, the clock is controlled |
| an application in a window that a human sees too | `app --gui --control /tmp/socket` | the agent and the mouse drive the same state |
| any application's window, also one without a `--control` option | `ZELAZO_CONTROL=/tmp/socket app` | every window made by `zelazo_shell` serves the protocol there unless its options chose otherwise |

### The work loop

1. `tree` as an outline, `{"outline": true, "on_screen": true}`: a line per node with its key, state and place, the whole screen for a few kilobytes. As JSON only with a filter: `{"interactive": true, "on_screen": true}` (what can be pressed and is on the screen; `visible` only drops hidden nodes and keeps those scrolled out of sight), `{"text": true, "within": {"key": "dialog"}}` (what is written in the dialog). The whole tree of a screen is tens of kilobytes.
2. Input by what you see: `{"action": "click", "target": {"find": {"text": "Save", "role": "button"}}}`. The `find` selector must hit exactly one node; error `-32007` lists the keys of the hits, then add `within`, `role` or `nth`. A key (`{"key": "save"}`) is safer when you know it. A place on a canvas, a chart or a slider is `{"at": {"key": "chart", "x": 120, "y": 40}}`: the point of that node from its top left corner, so the agent does not add the node's window rectangle from `tree` to the offset itself (and the press lands on whatever lies there, as a user's would).
3. `diff` instead of another `tree`: a few sentences about what the input changed (`button "Save" (save): state {} -> {"disabled":true}`); `{"brief": true}` leaves out the typed `changes`, which repeat the sentences.
- A flick (a list that glides on, a tumbler that spins): `{"action": "swipe", "from": ..., "to": ..., "ms": 80}` moves the finger over 80 ms of the application's clock and lifts it at speed; then `{"method": "wait", "params": {"still": true}}` lets the glide end and says after how many ms of the application clock (`clock` with `advance_ms` does too, without saying when it stopped); `sample` with the swipe as `input` records the glide itself, a moment of the tape at a time, with `gliding: true` while it moves, and the application hears every 16 ms frame of it in between, as in a window (`drag` with `ms` does the same with the mouse, for nodes with `drag_scrolls` or `on_slide`). Without `ms` the finger rests before lifting and nothing glides. A tap on a list less than 100 ms after it stopped moving (the finger lifted, the glide ended) only lands on it and clicks nothing, as on the device: move the clock on first.
- A zoom (a `zoom_view`, a node with `Element::on_pinch`): `{"action": "pinch", "target": {"key": "photo"}, "scale": 1.5}` is one step of two fingers spreading around the target (below 1 pinches; `"rotation"` in radians, clockwise, turns them too, and `scale` may be left out); repeat it for a longer gesture. `messages` is empty when nothing there listens for pinches.
4. When the effect arrives with a delay (a background task, a service in another thread): `wait` for a node or for its disappearance, with `timeout_ms`. For application timers (`Task::after`) add `advance_ms`, because the clock stands still without a window.
5. `screenshot` (the whole screen, a node or a region; with `path` it writes the PNG to a file and answers with the path, which an image-reading tool opens) only when appearance matters; `diagnostics` after every view change - an empty list is the pass condition.
6. How the widgets look hovered, held down and focused, without clicking around: `poses` (`{"path": "/abs/tmp/login", "brief": true}`) puts every visible interactive node through each state, takes it back, and answers with `problems` (empty is the pass condition) and, with `path`, writes `login.png` - a row per node at rest, hovered, pressed, focused - to open with an image tool. `within` limits it to a dialog or a panel. One node held in one state for a closer look: `input` `{"action": "pose", "target": {...}, "pose": "pressed"}`, then `screenshot` with `target`, then `pointer_leave`. A press is a real press: a slider jumps to the middle, a node with `on_pointer_down` hears it (and the release as it is taken back).
7. Whether a screen holds up to use, without writing the clicks: `explore` (`{"seed": 1, "steps": 300, "report": "/abs/tmp/explore"}`) acts as a user would on everything reachable, untried controls first, and answers `passed` with `errors` and the `last_steps` before the first one; `never_hit` lists controls it could not reach. It never presses what the application marked destructive, nor what `deny` names; on an application with live data pass `live: true` and expect it to refuse while controls that look destructive are unmarked. A failure is reproduced by the same `seed` and `steps`, or step by step from `steps.jsonl`.
8. When the user means something on the screen that words do not name ("this one is too wide"): `{"method": "window", "params": {"pick": true}}` in an application started with `--control` lets them click it, and the answer has its key, role and rectangle (`picked`, `docs/PROTOCOL.md`). The connection waits until they do, so ask on one of its own.

### What the protocol says about agent errors

- `-32006 covered`: the node lies under a dialog, a menu, the on-screen keyboard or another control drawn over its centre. A user would not be able to press it either; first close what covers it (the message names both nodes).
- A click by `key` or `idx` on a node that listens for nothing (an icon, a label inside a card) lands on the nearest ancestor that listens, as a user's press there would; `find` and a point do the same.
- `-32002` with "disabled": the button is disabled - this is usually information about the application state, not a selector error; it also applies to a disabled node nobody listens on.
- `-32001 no_such_node` after `find`: the text is not on the screen. Check `tree` with `text: true`; the text may be translated or truncated with an ellipsis (the tree carries the full text).
- `-32008 timeout` from `wait`: `data.applied_messages` says whether anything arrived in that time.

### Writing a screen with the protocol

- `set` with `node.patch` changes a node of the running application (`layout`, `style`, text) without a rebuild: good for finding a spacing or a color before it goes into code. `reset_nodes` undoes everything.
- `set` with `theme.toml` swaps the theme live.
- `screens` lists the registered screen states and takes a screenshot of any of them without touching the running application.
- `record` and `replay` save and replay a session as a message log: a found bug becomes a test.

### Rules that save time

- Every clickable node has a name (`named`), and keys are stable and readable (`contact-edit`, not `btn3`): a test and an agent find them without guessing. The application should have a test that enforces this for every screen.
- To see what a test sees (a dialog that only a test opens, the state a failing test stopped in), run it with `ZELAZO_TEST_SHOTS=tmp/shots`: every harness leaves `tmp/shots/<test name>.png` and `.tree.json` when it is dropped, without touching the test.
- Every screen has an id in the registry and can be brought up from the command line (`--screen <id>`), on placeholder data, without services.
- An animation is checked without watching: `sample {input, at_ms: [0, 50, 100, ...]}` gives a tape (what changed at each moment, whether the transition lasts); the same by hand: an input, then alternately `clock {advance_ms: 50}` and `diff {paint: true}`. A spinner or anything else the application turns with its own timers is `animating: false` - look at `timer_in_ms` (the frame it asked for) and at the lines; `within: {key: ...}` cuts the tape to one node, otherwise a ring of sixty pieces fills it. A `--png` picture is still for repeatable screenshots, while `--tape` and `sample` run what moves.
- `tree {outline: true, on_screen: true}` is the shortest description of a screen to read; `tree {paint: true}` only when you ask about colors, because the tree grows.
- Animations in screenshots stand on the first frame, otherwise two screenshots of the same screen differ.
- Stdout in `--stdio` and `--mcp` belongs to the protocol: the application log must go elsewhere.
- Services on real time (threads, tokio) do not listen to `clock`: you wait for them with `wait`, and in tests you replace them with a backend that the test publishes itself.


## Screen comparison and regression protection

A zelazo application screen can be described in three ways, each catching different regressions. All of them are produced without a window and without an X server, from the same frame.

| what | from where | what it catches | what it does not catch |
|---|---|---|---|
| pixels (`--png FILE`) | the CPU reference renderer | everything visible: color, font, a one-pixel shift | does not say what changed, only where |
| tree (`--tree FILE`, `tree.json`) | `Harness::tree()`: every node with its key, role, text, state, rectangle, layer, text tokens, and what covers it | a change named in words: a node disappeared, moved, changed text or state | changes of drawing alone (a different shade, a different shape) |
| frame numbers (`stats.json`) | `Harness::stats()` | a cost regression: number of commands, damaged area, diagnostics | appearance |

The rule: pixels say **that** a screen changed, the tree says **what** changed. That is why the tools keep both side by side. What has to be frozen for a screenshot to be reproducible, which screens an application should have (every widget in every state) and what to do when a difference appears: "Keeping a screen from changing unnoticed" above.

### Structural difference (`TreeDump::diff`)

`zelazo_test::TreeDump::diff(&self, after) -> TreeDiff` pairs nodes by key path (`root/actions/save`) and returns a list of `TreeChange` changes: `added`, `removed`, `moved` (`dx`, `dy`, `inside`), `resized` (`dw`, `dh`), `changed` (`field`: `text`, `name`, `description`, `role`, `state`, `visible`, `interactive`, `layer`, `foreground`, `typography`, `points`; `before`, `after`). Each change is printed as a sentence:

```
label "Saved" (banner) appeared
group (actions) moved 42 px down (with 5 nodes inside)
button "Save" (save): state {} -> {"disabled":true}
button "Delete" (delete) disappeared
heading "Contacts (3)" (title): text "Contacts" -> "Contacts (3)"
```

The rules that keep the report short: a subtree that disappeared or appeared is named once (by the node at the top); a node moved by the same amount as its parent is not listed, only counted in its parent's `inside`; three or more children of one node moved by the same amount are one sentence (`40 nodes in list "Contacts" (contact-list) moved 400 px up`: the list scrolled); `covered_by` is not compared (it changes on every menu opening and says nothing about the screen); differences below 0.01 px are rounding and are not a change. Six or more children of one node that appeared or disappeared together (a settings page swapped for another) are one sentence with the count, the parent and the first three (`30 nodes in group (settings-pane) (label "Device name:" ..., ... and 27 more) disappeared`); a node that was disabled or enabled says so once through `state`, without repeating it in `interactive` or in the `foreground` of itself and of what is inside it (the label of a button that went grey).

Where to use it:

- **Test**: `let before = ui.tree()?; ...; let diff = before.diff(&ui.tree()?); assert_eq!(diff.lines(), [...])` - an assertion on what an input changed on the screen, instead of on single fields.
- **Protocol** (`docs/PROTOCOL.md`, method `diff`): after an input the agent calls `diff` and gets a few sentences instead of reading the whole tree again.
- **Files**: `cargo run -p zelazo-test --example tree_diff -- before.json after.json [--json]` (exit code 1 when there are differences); the files come from `--png a.png --tree a.json` of any application using `zelazo_shell::cli`.

### Two versions of the same code (`just screens`)

`tools/visual/compare_visuals.py` with the configuration `tools/visual/screens.json` renders the screens of two revisions (the second is the working tree by default; another revision is exported through `git worktree` to `tmp/visual` and built with a shared `target` directory), and sends the result to data_storer as snapshots, which the server compares pixel by pixel. The "after" side is rendered twice, a screen that differs between runs gets the `unstable` mark.

- `just compare_screens REF [REF2]` - a local report in `tmp/visual/compare/<time>/`, nothing is sent.
- `just screens` (`compare_screens_upload`) - the same with an upload to data_storer (`DATA_STORER`, otherwise `127.0.0.1:8787`, then the docker gateway).
- The configuration key `tree_args` (`["--tree", "{tree}"]`) makes every screen save its tree next to the screenshot (`<name>.tree.json`). When both sides were rendered locally, the report gets `structure.md` and `structure.json`: for every screen whose tree changed, a list of sentences as above. A revision from before the `--tree` option is rendered without a tree (the tool retries the command without it), so the structural report appears from the first pair of revisions that both have it.
- The trees travel to data_storer together with the images (the server takes only raster files as screens, stores the rest), so they can be downloaded from the snapshot address.
- More than the tree: `optional_args` of the config (for every screen) and of a screen entry (for its screens) are groups of options added when the revision knows them, each naming `{stats}` (`<name>.stats.json`, the frame numbers), `{tape}` (`<name>.tape.json`, what the screen does by itself in its first second), `{strip}` (`<name>.strip.png`, the same as pictures) or `{poses}` (`<name>.poses.png` and `.poses.json`, the pose sheet). A revision that refuses an option loses only the group that names it. `tapes` of an entry records an animation after an input in an extra run: `{"name": "switch", "only": {"page": "0"}, "input": {"action": "click", "target": {"key": "toggle"}}, "ms": 300}` writes `<name>.switch.tape.json` and `<name>.switch.strip.png` for the screens whose fields match `only`. Everything a screen writes beside its picture is copied into the report and uploaded with it; a pose sheet is a picture, so data_storer compares it as a screen of its own (`<name>.poses`).
- `stats.md` and `stats.json` of the report: every screen whose numbers moved (nodes, commands, drawn commands, glyphs, solved and placed nodes, errors, warnings), the ones that cost more first, marked `(the same pixels)` when the picture did not change: `editor (the same pixels): commands 21 -> 28 (+7), solved nodes 7 -> 10 (+3)`.
- data_storer compares the uploaded tapes itself (`tools/data_storer/src/tapes.rs`, the format in its README, "Animation tapes of a screen"): the card of a screen lists under "Motion" the same sentences as `motion.md`, the tape named in front (`after switch: the screen settles at 176 ms instead of 112 ms`, `by itself: ...` for the idle tape), and the toolbar's `motion changed` chip shows those screens even when their pixels are identical; under the sentences the card plots each channel that differs for both sides on one time axis (before dashed grey, after blue). The strip of the same tape (`<name>.switch.strip`) is a card of its own, usually `resized` when the animation got longer.
- `motion.md`, `motion.json` and `motion.html` of the report: every tape both sides wrote, compared by `tape_diff` (see "Animations" below); the page draws the curves of both sides for every node a change names (drawn `x`, `y`, `width`, `height` and the alpha of a color, before dashed grey, after blue) and its colors as a strip of swatches a moment each; under the sentences of a tape stand the picture strips of both sides (`<name>.strip.png`, embedded, before left, after right), so a longer animation is a longer column of frames on the right. For example, with the `quick` motion of the dark theme made 200 ms long:

```
motion: 2 of 99 tapes changed (tmp/visual/compare/<run>/motion.html)
  gallery__page0__dark.switch: the screen settles at 176 ms instead of 112 ms (+1)
## gallery__page0__dark.switch
- the screen settles at 176 ms instead of 112 ms
- label "The switch fades this note in and out" (fading) moves 16-176 ms instead of 16-112 ms
```

### External reference (a port from another toolkit)

When an application is meant to look like its original in another toolkit, the reference is the original's PNGs, one per screen id, with the same names. A recipe that worked for the device application port:

1. The screen id registry is one for both implementations; each binary supports `--screen <id> --png file`.
2. The tool computes the share of pixels that differ by more than a per-channel tolerance (24 levels: that is what separates two font rasterizers on glyph edges). Up to 3% a screen reads as identical, above 8% the difference is visible.
3. To find the cause: a three-part image (reference, ours, difference mask), a full-resolution crop and a crop magnified 4-6 times side by side. The agent views the PNG and fixes until the threshold; a percentage without looking at the image proves nothing.
4. Typical sources of differences, in order of frequency: line height and baseline position (every toolkit computes the line box differently - the original's rule has to be adopted), wrapped text (a different line spacing than in a single line), fractional coordinates, the drawing order of border and fill, the rasterization size of SVG icons.
5. data_storer compares two implementations as `peers`: `compare_visuals.py --dirs A B --implementations egui zelazo --rev <commit>`.

### Animations (the `sample` tape and its comparison)

An animation is a function of the application clock, and the clock in the harness is controlled (`Harness::advance`, protocol `clock`), so an animation can be checked without waiting and without recording video. Two runs of the same animation are compared as curves: for every node that moves, how it is drawn at each moment.

**What a tape holds** (`zelazo_test::Tape`, `format: 2`): the moments (`at_ms`, a frame of 16 ms apart by default), per moment whether a transition or a glide still wants frames (`animating`), and a track for every node whose look changed: its key path, a name a person reads (`button "Save" (save)`), its look before the input (`rest`) and at each moment (`looks`, `null` where it is not drawn). A look is what the display list of that frame holds: `drawn` (`[x, y, w, h]` around everything the node draws, so its own transform, an entrance slide or scale and an overshoot are in it), the colors `fill`, `border`, `ink` after the transition and every opacity above the node (the alpha of the color), and `turn`, the degrees its spinning line is turned by (`Polyline::spinning`), so a spinner whose box stays the same through a turn is still on the tape. Nodes that stood still are left out, so a tape of a whole screen stays small.

**Recording one:**

- In a test: `let tape = h.tape(&Tape::moments(16, 400), |h| h.click("card"))?;` (`start` doing nothing records what the screen does by itself: an entrance, a spinner).
- From the command line of any application through `zelazo_shell::cli`: `--png a.png --tape a.tape.json [--tape-input JSON] [--tape-ms 1000] [--tape-strip a.strip.png]`, for example `gallery --png g.png --page 0 --tape toggle.tape.json --tape-input '{"action":"click","target":{"key":"toggle"}}' --tape-ms 300`. `--tape-input` takes the arguments of the protocol's `input`.
- Over the protocol: `sample` with `tape: true` adds `tape` to the answer, next to the sentences of every step.
- **As pictures** (`--tape-strip FILE`, `sample` with `strip: PATH`): the box around everything that moved (6 px of room), at rest and at every moment its looks changed (at most 16 pictures), side by side in rows up to 1600 px wide, each with a blue bar under it as long as its moment is far into the tape; nothing is written when nothing moved. A strip is a picture, so the screen sweep uploads it as a screen of its own (`<name>[.<tape>].strip`) and data_storer compares two runs pixel by pixel: a longer or shorter animation is a strip of another size, another curve another picture in the same cell.

**Comparing two:** `Tape::compare(&after, Tolerance { px: 0.5, levels: 2, ms: 0, degrees: 0.5 })`, or from files `cargo run -p zelazo-test --example tape_diff -- before.tape.json after.tape.json [--json] [--px 0.5] [--levels 2] [--ms 0] [--degrees 0.5]` (exit code 1 when they differ). Per node it says, beyond the tolerance:

```
the screen settles at 256 ms instead of 128 ms
group (card) moves 16-256 ms instead of 16-128 ms
group (card) ends with fill #ff8c4f instead of #4f8cff
group (card) x at 48 ms is 40 px instead of 78.4 px
label "The switch fades this note in and out" (fading) animates now, 16-112 ms
button "Primary" (primary) no longer animates (it moved at 0 ms in one step)
```

The order of questions it answers: did the whole screen come to rest at another moment (`settles`); does a node move only in one of the runs (`animates now`, `no longer animates`: a motion token lost or added); does it move over another stretch of time (`moves A-B ms instead of C-D ms`; a jump is `at 0 ms in one step`); does it start or end at another value (`starts with`, `ends with`, per channel: `shown`, `x`, `y`, `width`, `height`, `fill`, `border`, `ink`, `turn`, the turn the short way round: 350 and 10 degrees are 20 apart); and only when start, end and timing agree, the moment its curve strays furthest (`x at 48 ms is 40 px instead of 78.4 px`: another easing). Three or more nodes with the same change are one sentence. Both tapes must be taken at the same moments; otherwise the comparison says only that.

**Pinning one in a test** (a golden tape, a dozen kilobytes of JSON instead of a picture per frame): record it and call `Tape::check_stored`; with `UPDATE_GOLDEN=1` it writes the file, otherwise it compares and fails with the sentences above.

```rust
let tape = h.tape(&Tape::moments(16, 320), |h| h.click("toggle"))?;
if let Err(error) = tape.check_stored(&data.join("switch.tape.json"), Tolerance::default()) {
    panic!("{error}");
}
```

With the `quick` motion of the dark theme made 200 ms long, `examples/gallery/tests/motion.rs` fails with:

```
.../examples/gallery/tests/data/switch.tape.json: the animation changed:
- the screen settles at 176 ms instead of 112 ms
- label "The switch fades this note in and out" (fading) moves 16-176 ms instead of 16-112 ms
run with UPDATE_GOLDEN=1 only for a deliberate change
```

Tests: `crates/zelazo-test/tests/all/tape.rs` (another curve, another length, another end color, a jump instead of a motion, the same run twice), `crates/zelazo-protocol/tests/all/paint.rs`.

Without a tape, a transition can still be followed step by step: `TreeNode::paint` (`fill`, `border`, `ink` of that frame) is in the tree on request (`Harness::tree_painted()`, protocol `tree` with `paint: true`), `diff` with `paint: true` says in sentences what changed color, and `sample` without `tape` answers with sentences per step (`{at_ms, lines, animating, gliding, timer_in_ms}`; `crates/zelazo-protocol/tests/all/paint.rs`).

### Screen description in data_storer (`<screen>.elements.json`)

data_storer compares not only pixels. A snapshot can carry next to each image a description of the screen in a general format (not only for zelazo): `<screen>.elements.json` = `{format: 1, elements: [{id, kind, text, rect: [x, y, w, h], attrs: {name: text}}]}`. Other repositories (the ported application, a toolkit it is compared with) write it in this form. When both sides of a comparison describe the screen, the screen card on the comparison page shows a list of sentences: "button "Save" (save) moved by (+2, 0) px", "8 elements moved by (0, +40) px: ...", "name-text changed foreground: "color.on_surface" -> "color.on_surface_muted"", "label "Old" (old) disappeared" - also when no pixel changed (a change of state, accessibility name, order). Elements moved by the same vector are one sentence, because a row added above moves everything below it.

- `tools/visual/compare_visuals.py` writes this file itself from each screen's `tree.json` (`write_elements`: visible nodes, `id` = key, `kind` = role, `text` = text or name, `attrs` = state and color tokens), so `just screens` uploads it with no change in the application. In `--dirs` mode (external reference) it takes ready `<name>.elements.json` from the directory if they are there - an original in another toolkit can produce them from its accessibility tree.
- Server: `tools/data_storer/src/elements.rs`, the field `items[].changes` of the `image-comparison` template (optional, so old uploads and other senders work unchanged), described in `tools/data_storer/README.md` ("Elements of a screen").
- The local report (`structure.md` from `TreeDump::diff`) stays: it knows the parents, so it folds subtrees ("3 nodes in group (profile) moved 40 px down (with 5 nodes inside)"); the server knows only a flat list.
