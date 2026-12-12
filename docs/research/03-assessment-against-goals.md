# Assessment against your goals

Goals: (1) a good cross-platform GUI, (2) created by AI, (3) strong typing and wide, step-by-step errors, (4) efficient, little CPU/GPU, (5) ecosystem reuse, own implementation only where needed.

Scale 0-5, **a subjective assessment based on 01/02**, not a benchmark. Columns with [M] data (compilation, size) are the most reliable. To be verified by measurement before a decision.

| | AI loop (fast build + headless tests + inspection) | Types and errors per step | Idle CPU/GPU | Performance under load | A11y + IME | Ecosystem reuse | Maturity | Sum |
|---|---|---|---|---|---|---|---|---|
| egui | 5 (build 0.5-1 s, kittest, egui_mcp) | 3 (runtime ids, no schema) | 2 (full window redraw) | 3 | 4 | 4 | 5 | **26** |
| iced | 4 (build 1-6 s, headless testing) | 4 (Message enum, strong Elm) | 4 (reactive rendering) | 3 | 2 | 4 | 4 | **25** |
| Slint | 3 (interpreter 1-2 s but full compilation minutes) | **5** (DSL + enums + compiler with locations) | **5** (retained, dirty regions) | 4 | 5 | 3 (own stack, FemtoVG/Skia) | 5 | **30** |
| GPUI | 2 | 4 | 3 | 5 | 2 | 2 | 3 | **21** |
| Xilem/Masonry | 3 | 4 | 4 | 4 | 3 | **5** (Vello/Parley/Taffy/AccessKit) | 2 | **25** |
| Dioxus Native | 4 (RSX hot reload) | 3 | 3 | 3 | 3 | 4 | 2 | **22** |
| Rune | 5 (headless first, hot patch plan) | 3 (`El` type-erased) | 5 (plan: idle stands still) | 4 (plan) | 2 (plan) | 4 (Parley, Taffy, wgpu, AccessKit) | 1 | **24** (but potential, not fact) |

## Conclusions

1. **Slint** wins on "types + errors + idle + a11y", loses on the compile time of a large UI and on licensing. The compile problem is the biggest for AI (every iteration takes minutes), but the bad loop disappears in the `.slint` interpreter mode (1-2 s). [M]
2. **egui** wins on the AI iteration loop and on tools (kittest, mcp, AccessKit), loses on idle (full redraw) and on "to the pixel" layout. [M]
3. **Xilem/Masonry** is the one whose *blocks* are worth reusing (Vello, Parley, Taffy, AccessKit) regardless of the framework itself. [W]
4. **Rune** has the best assumptions for AI (headless PNG + tree dump + scripted input, the same tree as a11y, springs on the render thread, no work at idle), but today it is one company's plan.
5. None gives "step-by-step errors" out of the box - that is a layer to build (05).
