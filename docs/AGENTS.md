# The agent path

How an agent (a model driving tools) works with a zelazo application: it starts it without a window, reads the screen as data, drives it and checks the effects. Method details: `docs/PROTOCOL.md`; comparing screens: `docs/SCREEN_COMPARISON.md`.

## Three ways to start

| goal | command | notes |
|---|---|---|
| one screenshot | `app --png file.png [--tree file.json]` | tens of ms, no window and no Xvfb; the PNG is viewed with an image-reading tool |
| talking to a live application | `app --stdio` (JSON-RPC, one line per message) or `--mcp` (`zelazo_*` tools) | the application runs without a window, the clock is controlled |
| an application in a window that a human sees too | `app --gui --control /tmp/socket` | the agent and the mouse drive the same state |
| any application's window, also one without a `--control` option | `ZELAZO_CONTROL=/tmp/socket app` | every window made by `zelazo_shell` serves the protocol there unless its options chose otherwise |

## The work loop

1. `tree` with a filter, not the whole tree: `{"interactive": true, "on_screen": true}` (what can be pressed and is on the screen; `visible` only drops hidden nodes and keeps those scrolled out of sight), `{"text": true, "within": {"key": "dialog"}}` (what is written in the dialog). The whole tree of a screen is tens of kilobytes.
2. Input by what you see: `{"action": "click", "target": {"find": {"text": "Save", "role": "button"}}}`. The `find` selector must hit exactly one node; error `-32007` lists the keys of the hits, then add `within`, `role` or `nth`. A key (`{"key": "save"}`) is safer when you know it. A place on a canvas, a chart or a slider is `{"at": {"key": "chart", "x": 120, "y": 40}}`: the point of that node from its top left corner, so the agent does not add the node's window rectangle from `tree` to the offset itself (and the press lands on whatever lies there, as a user's would).
3. `diff` instead of another `tree`: a few sentences about what the input changed (`button "Save" (save): state {} -> {"disabled":true}`); `{"brief": true}` leaves out the typed `changes`, which repeat the sentences.
- A flick (a list that glides on, a tumbler that spins): `{"action": "swipe", "from": ..., "to": ..., "ms": 80}` moves the finger over 80 ms of the application's clock and lifts it at speed; then `{"method": "wait", "params": {"still": true}}` lets the glide end and says after how many ms of the application clock (`clock` with `advance_ms` does too, without saying when it stopped); `sample` with the swipe as `input` records the glide itself, a moment of the tape at a time, with `gliding: true` while it moves, and the application hears every 16 ms frame of it in between, as in a window (`drag` with `ms` does the same with the mouse, for nodes with `drag_scrolls` or `on_slide`). Without `ms` the finger rests before lifting and nothing glides. A tap on a list less than 100 ms after it stopped moving (the finger lifted, the glide ended) only lands on it and clicks nothing, as on the device: move the clock on first.
- A zoom (a `zoom_view`, a node with `Element::on_pinch`): `{"action": "pinch", "target": {"key": "photo"}, "scale": 1.5}` is one step of two fingers spreading around the target (below 1 pinches); repeat it for a longer gesture. `message` is null when nothing there listens for pinches.
4. When the effect arrives with a delay (a background task, a service in another thread): `wait` for a node or for its disappearance, with `timeout_ms`. For application timers (`Task::after`) add `advance_ms`, because the clock stands still without a window.
5. `screenshot` (the whole screen, a node or a region; with `path` it writes the PNG to a file and answers with the path, which an image-reading tool opens) only when appearance matters; `diagnostics` after every view change - an empty list is the pass condition.
6. How the widgets look hovered, held down and focused, without clicking around: `poses` (`{"path": "/abs/tmp/login", "brief": true}`) puts every visible interactive node through each state, takes it back, and answers with `problems` (empty is the pass condition) and, with `path`, writes `login.png` - a row per node at rest, hovered, pressed, focused - to open with an image tool. `within` limits it to a dialog or a panel. One node held in one state for a closer look: `input` `{"action": "pose", "target": {...}, "pose": "pressed"}`, then `screenshot` with `target`, then `pointer_leave`. A press is a real press: a slider jumps to the middle, a node with `on_pointer_down` hears it (and the release as it is taken back).
7. Whether a screen holds up to use, without writing the clicks: `explore` (`{"seed": 1, "steps": 300, "report": "/abs/tmp/explore"}`) acts as a user would on everything reachable, untried controls first, and answers `passed` with `errors` and the `last_steps` before the first one; `never_hit` lists controls it could not reach. It never presses what the application marked destructive, nor what `deny` names; on an application with live data pass `live: true` and expect it to refuse while controls that look destructive are unmarked. A failure is reproduced by the same `seed` and `steps`, or step by step from `steps.jsonl`.

## What the protocol says about agent errors

- `-32006 covered`: the node lies under a dialog, a menu, the on-screen keyboard or another control drawn over its centre. A user would not be able to press it either; first close what covers it (the message names both nodes).
- A click by `key` or `idx` on a node that listens for nothing (an icon, a label inside a card) lands on the nearest ancestor that listens, as a user's press there would; `find` and a point already did this. Before, such a click succeeded and did nothing.
- `-32002` with "disabled": the button is disabled - this is usually information about the application state, not a selector error; it also applies to a disabled node nobody listens on (before, such a click "succeeded" with an empty response).
- `-32001 no_such_node` after `find`: the text is not on the screen. Check `tree` with `text: true`; the text may be translated or truncated with an ellipsis (the tree carries the full text).
- `-32008 timeout` from `wait`: `data.applied_messages` says whether anything arrived in that time.

## Writing a screen with the protocol

- `set` with `node.patch` changes a node of the running application (`layout`, `style`, text) without a rebuild: good for finding a spacing or a color before it goes into code. `reset_nodes` undoes everything.
- `set` with `theme.toml` swaps the theme live.
- `screens` lists the registered screen states and takes a screenshot of any of them without touching the running application.
- `record` and `replay` save and replay a session as a message log: a found bug becomes a test.

## Rules that save time

- Every clickable node has a name (`named`), and keys are stable and readable (`contact-edit`, not `btn3`): a test and an agent find them without guessing. The application should have a test that enforces this for every screen.
- To see what a test sees (a dialog that only a test opens, the state a failing test stopped in), run it with `ZELAZO_TEST_SHOTS=tmp/shots`: every harness leaves `tmp/shots/<test name>.png` and `.tree.json` when it is dropped, without touching the test.
- Every screen has an id in the registry and can be brought up from the command line (`--screen <id>`), on placeholder data, without services.
- An animation is checked without watching: `sample {input, at_ms: [0, 50, 100, ...]}` gives a tape (what changed at each moment, whether the transition lasts); the same by hand: an input, then alternately `clock {advance_ms: 50}` and `diff {paint: true}`. A spinner or anything else the application turns with its own timers is `animating: false` - look at `timer_in_ms` (the frame it asked for) and at the lines; `within: {key: ...}` cuts the tape to one node, otherwise a ring of sixty pieces fills it. A `--png` picture is still for repeatable screenshots, while `--tape` and `sample` run what moves.
- `tree {text: true, on_screen: true}` is the shortest description of a screen to read (button names once, without their labels); `tree {paint: true}` only when you ask about colors, because the tree grows.
- Animations in screenshots stand on the first frame, otherwise two screenshots of the same screen differ.
- Stdout in `--stdio` and `--mcp` belongs to the protocol: the application log must go elsewhere.
- Services on real time (threads, tokio) do not listen to `clock`: you wait for them with `wait`, and in tests you replace them with a backend that the test publishes itself.
