# The "AI-first typed GUI" design - proposal and open questions

Conclusions from 01-04 translated into an architecture. This is a proposal for discussion, nothing has been implemented or measured.

## Guiding principle

AI works best when (a) the UI format is narrow, typed and validatable, (b) every error says *in which step* and *what to fix*, (c) the "change -> build -> look -> asserts" loop takes seconds, and the result is readable by a machine (a tree, not only a screenshot).

## A pipeline with separate errors per step

Every step has its own error enum (`thiserror`), a stable code (`E-LAYOUT-004`), a node path in the tree (`root/form/field[email]`), a "why" and a "how to fix". Errors are collected (not fail-fast) - the AI gets the full set at once.

| Step | Input -> output | Example errors |
|---|---|---|
| 1. Parse/Build | DSL/builder -> raw tree | unknown widget, wrong property, wrong literal type |
| 2. Validate (semantics) | tree -> validated | duplicate `key`, missing a11y name (like kittest 0.37), a nonexistent state reference, a forbidden nesting |
| 3. Resolve style/theme | tree + tokens -> styles | missing token, contrast below the WCAG threshold, missing font/glyph |
| 4. State binding | tree + `Model<T>` -> bindings | binding type mismatch, a dependency cycle |
| 5. Layout | styles -> rectangles | constraint conflict, infinite size, overflow without a policy |
| 6. Paint/Scene | rectangles -> scenes | an effect unsupported on the backend, a missing resource |
| 7. Render/Present | scene -> GPU/CPU | GPU device loss, fallback to CPU, frame timeout |
| 8. Input/Events | events -> intents | an event on a nonexistent node, a forbidden action in a state |

Typing techniques: newtypes for `NodeKey`, `ModelId<T>`, `Token<Color>`, `Px`/`Dp`; enums instead of strings; a typestate builder where worthwhile (e.g. a `Button` without `label` and without `accessible_name` does not compile); **a generated JSON Schema** for the IR, so an LLM can receive a strict schema (structured output).

## Layers (reuse vs own)

```
[ AI / human ]  ->  typed IR (serde + schemars)  <-- own, the core of the value
        |                      |
   validate/lint          golden tests, a11y dump, PNG
        |
   backend adapters (swappable):
     A) egui adapter        (reuse: egui + kittest + egui_mcp)
     B) Slint adapter/emit  (reuse: Slint, DSL generated from the IR)
     C) own renderer        (reuse: winit + wgpu/vello + parley + taffy + accesskit)
```

Path C makes sense only after A/B are validated on real screens; IME and a11y are then the main costs (Rune itself considers IME the riskiest area).

## Performance: concrete rules (independent of the backend)

- **Render on demand**: zero frames at rest; timers/animations ask for the next frame (`request_repaint_after` in egui [M]; reactive rendering in iced 0.14 [W]).
- **Damage tracking**: a retained scene + dirty regions (Slint has it [M]; in egui you have to hack it [M]).
- **Animations on the render thread / GPU** (Rune's idea: spring trajectories without a new view/layout).
- **Few draw calls**: batch by texture, do not clip what fits [M]; one texture per video stream.
- **List virtualization** (a sum tree of heights, only visible rows + overscan).
- **Fallback without a GPU**: `vello_cpu` / `tiny-skia` / Slint software.
- **Built-in measurement**: a frame counter, the time of each pipeline step (the same split as the errors), draw calls, the number of dirty nodes; CI asserts on "idle = 0 frames".

## The loop for the agent (headless-first)

1. `cargo run -- --headless --screen X --png out.png --tree out.json` (PNG + a11y/semantic tree + dimensions).
2. Scripted input (`click(node_key)`, `type(node_key,"...")`, `advance_time(16ms)`), a deterministic clock (Rune has a shared clock with time-scaling).
3. Asserts on the tree (not on pixels): role, name, state, rectangle; pixels only for goldens with a threshold.
4. An error report in machine-readable (JSON) and human format.
5. Hot reload: tokens/ms literals; the rest through an incremental build; in Slint the interpreter 1-2 s [M].

## Recommended plan (to be confirmed)

1. **Week 1-2**: IR + validate + per-step errors + a headless runner with one backend. Backend: **egui** (the fastest loop, kittest, mcp, cheap tests) - enforce a skeleton of `Context` palettes and `widget_info`.
2. **In parallel**: a small Slint-emit spike (IR -> `.slint`) to assess types/errors/idle without the cost of writing the DSL by hand; measure the compile time at a realistic size.
3. **Renderer spike** (only if A/B do not meet idle/text): `winit + wgpu + vello + parley + taffy + accesskit` with one screen; measure idle CPU/GPU, text, IME on Windows/Linux/macOS.
4. The decision own engine vs adapter only after these spikes, with numbers.

## Open questions for you (they affect the choice)

- Platform targets: is desktop (Win/Linux/macOS) enough, or also mobile/web/embedded?
- License: is GPL-3/commercial (Slint) an option?
- Are a11y/IME (CJK) important from the start? This is the most expensive with an own engine.
- Application type: tools/dashboards (egui OK) or a consumer product with its own look (own renderer or Slint)?
- Should the UI source be an LLM writing Rust, a DSL, or JSON/IR? (JSON IR = the safest).
