# Screen comparison and regression protection

A zelazo application screen can be described in three ways, each catching different regressions. All of them are produced without a window and without an X server, from the same frame.

| what | from where | what it catches | what it does not catch |
|---|---|---|---|
| pixels (`--png FILE`) | the CPU reference renderer | everything visible: color, font, a one-pixel shift | does not say what changed, only where |
| tree (`--tree FILE`, `tree.json`) | `Harness::tree()`: every node with its key, role, text, state, rectangle, layer, text tokens, and what covers it | a change named in words: a node disappeared, moved, changed text or state | changes of drawing alone (a different shade, a different shape) |
| frame numbers (`stats.json`) | `Harness::stats()` | a cost regression: number of commands, damaged area, diagnostics | appearance |

The rule: pixels say **that** a screen changed, the tree says **what** changed. That is why the tools keep both side by side. What has to be frozen for a screenshot to be reproducible, which screens an application should have (every widget in every state) and what to do when a difference appears: `docs/DEBUG_AND_REGRESSION_GUIDE.md`.

## Structural difference (`TreeDump::diff`)

`zelazo_test::TreeDump::diff(&self, after) -> TreeDiff` pairs nodes by key path (`root/actions/save`) and returns a list of `TreeChange` changes: `added`, `removed`, `moved` (`dx`, `dy`, `inside`), `resized` (`dw`, `dh`), `changed` (`field`: `text`, `name`, `role`, `state`, `visible`, `interactive`, `layer`, `foreground`, `typography`, `points`; `before`, `after`). Each change is printed as a sentence:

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

## Two versions of the same code (`just screens`)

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

## External reference (a port from another toolkit)

When an application is meant to look like its original in another toolkit, the reference is the original's PNGs, one per screen id, with the same names. A recipe that worked for the device application port:

1. The screen id registry is one for both implementations; each binary supports `--screen <id> --png file`.
2. The tool computes the share of pixels that differ by more than a per-channel tolerance (24 levels: that is what separates two font rasterizers on glyph edges). Up to 3% a screen reads as identical, above 8% the difference is visible.
3. To find the cause: a three-part image (reference, ours, difference mask), a full-resolution crop and a crop magnified 4-6 times side by side. The agent views the PNG and fixes until the threshold; a percentage without looking at the image proves nothing.
4. Typical sources of differences, in order of frequency: line height and baseline position (every toolkit computes the line box differently - the original's rule has to be adopted), wrapped text (a different line spacing than in a single line), fractional coordinates, the drawing order of border and fill, the rasterization size of SVG icons.
5. data_storer compares two implementations as `peers`: `compare_visuals.py --dirs A B --implementations egui zelazo --rev <commit>`.

## Animations (the `sample` tape and its comparison)

An animation is a function of the application clock, and the clock in the harness is controlled (`Harness::advance`, protocol `clock`), so an animation can be checked without waiting and without recording video. Two runs of the same animation are compared as curves: for every node that moves, how it is drawn at each moment.

**What a tape holds** (`zelazo_test::Tape`, `format: 2`): the moments (`at_ms`, a frame of 16 ms apart by default), per moment whether a transition or a glide still wants frames (`animating`), and a track for every node whose look changed: its key path, a name a person reads (`button "Save" (save)`), its look before the input (`rest`) and at each moment (`looks`, `null` where it is not drawn). A look is what the display list of that frame holds: `drawn` (`[x, y, w, h]` around everything the node draws, so its own transform, an entrance slide or scale and an overshoot are in it), the colors `fill`, `border`, `ink` after the transition and every opacity above the node (the alpha of the color), and `turn`, the degrees its spinning line is turned by (`Polyline::spinning`, since format 2), so a spinner whose box stays the same through a turn is still on the tape. Nodes that stood still are left out, so a tape of a whole screen stays small.

**Recording one:**

- In a test: `let tape = h.tape(&Tape::moments(16, 400), |h| h.click("card"))?;` (`start` doing nothing records what the screen does by itself: an entrance, a spinner).
- From the command line of any application through `zelazo_shell::cli`: `--png a.png --tape a.tape.json [--tape-input JSON] [--tape-ms 1000] [--tape-strip a.strip.png]`, for example `gallery --png g.png --page 0 --tape toggle.tape.json --tape-input '{"action":"click","target":{"key":"toggle"}}' --tape-ms 300`. `--tape-input` takes the arguments of the protocol's `input`.
- Over the protocol: `sample` with `tape: true` adds `tape` to the answer, next to the sentences of every step.
- **As pictures** (`--tape-strip FILE`, `sample` with `strip: PATH`): the box around everything that moved (6 px of room), at rest and at every moment its looks changed (at most 16 pictures), side by side in rows up to 1600 px wide, each with a blue bar under it as long as its moment is far into the tape; nothing is written when nothing moved. A strip is a picture, so the screen sweep uploads it as a screen of its own (`<name>[.<tape>].strip`) and data_storer compares two runs pixel by pixel: a longer or shorter animation is a strip of another size, another curve another picture in the same cell. The first sweep with idle tapes found `settings__profile__saving__*`: the screen finishes its save by itself within its first second ("Saving..." becomes "Saved"), which a single picture never shows.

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

## Screen description in data_storer (`<screen>.elements.json`)

data_storer compares not only pixels. A snapshot can carry next to each image a description of the screen in a general format (not only for zelazo): `<screen>.elements.json` = `{format: 1, elements: [{id, kind, text, rect: [x, y, w, h], attrs: {name: text}}]}`. Other repositories (the ported application, a toolkit it is compared with) write it in this form. When both sides of a comparison describe the screen, the screen card on the comparison page shows a list of sentences: "button "Save" (save) moved by (+2, 0) px", "8 elements moved by (0, +40) px: ...", "name-text changed foreground: "color.on_surface" -> "color.on_surface_muted"", "label "Old" (old) disappeared" - also when no pixel changed (a change of state, accessibility name, order). Elements moved by the same vector are one sentence, because a row added above moves everything below it.

- `tools/visual/compare_visuals.py` writes this file itself from each screen's `tree.json` (`write_elements`: visible nodes, `id` = key, `kind` = role, `text` = text or name, `attrs` = state and color tokens), so `just screens` uploads it with no change in the application. In `--dirs` mode (external reference) it takes ready `<name>.elements.json` from the directory if they are there - an original in another toolkit can produce them from its accessibility tree.
- Server: `tools/data_storer/src/elements.rs`, the field `items[].changes` of the `image-comparison` template (optional, so old uploads and other senders work unchanged), described in `tools/data_storer/README.md` ("Elements of a screen").
- Checked on a separate server instance (port 8799, two states of the `profile` screen of the settings example): 17 sentences on the card, consistent with the local `structure.md`.
- The local report (`structure.md` from `TreeDump::diff`) stays: it knows the parents, so it folds subtrees ("3 nodes in group (profile) moved 40 px down (with 5 nodes inside)"); the server knows only a flat list.

What next: resolved colors (not tokens) and opacity in `attrs` once `TreeNode` gets them; the history of one screen across many snapshots ("when did button X change position"); a "structure change without a pixel change" filter on the comparison page.
