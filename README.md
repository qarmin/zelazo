# zelazo

A desktop-first GUI framework in pure Rust, built so that both people and AI agents can develop, test and debug an application quickly. It is its own core assembled from proven crates (taffy for layout, parley for text, vello_cpu as the CPU reference renderer, wgpu for the GPU, with glow (OpenGL ES 3 or 2) next to it for devices wgpu cannot drive, winit for windows, AccessKit for accessibility), not a layer over egui, iced or Slint.

Licensed under MIT OR Apache-2.0.

## Strengths

- **Built for AI debugging as much as for people:** every frame is a typed tree with stable keys; a running app is read, driven and screenshotted over JSON-RPC / MCP (`tree`, `find`, `click`, `diff`, `wait`) and reports stage times (`docs/DEBUGGING.md`).
- **Tests are first-class:** harness, golden screenshots, tree diffs, explorer, monkey, mock mode and full-application scenarios that also measure performance (`docs/WORKFLOW.md`).
- **Deterministic:** the CPU renderer is the reference, identical on x86_64 and aarch64; the GPU is verified against it.
- **Strongly typed:** enums, constants and typed keys instead of magic strings; problems are coded diagnostics, not panics, and a warning in a test is an error.
- **Cheap to run and to build:** idle draws nothing, frames are incremental, small pure Rust crates, hot reload, no GPU required (glow for weak ones); numbers in `docs/results/PERFORMANCE_ANALYSIS.md`.
- **Heavy content:** virtualized lists and tables, a code editor for large files, many video streams with YUV conversion on the GPU.
- **Pixel-exact styling** for ported designs and **simple cross-builds** (aarch64 Linux and Windows checked from Linux).

`docs/BEST_PRACTICES.md` section 1 lists the principles as short points an application can copy and track.

## Compared with other toolkits

A rough summary; measurements, code size, ecosystem, licensing and AI work are compared in depth in `docs/COMPARISONS.md`, `docs/results/DIFFERENCES_PERFORMANCE.md`.

| toolkit | model | where it is stronger than zelazo | where zelazo is stronger |
| --- | --- | --- | --- |
| egui | immediate mode, the whole UI rebuilt every frame | mature, large community, many examples, very fast to start | retained typed tree with stable keys, no id collisions, idle = 0 frames, incremental frames, deterministic screenshots, control protocol built in |
| iced | Elm (state, update, view) | larger community, COSMIC desktop behind it | same Elm model plus a richer widget set (tables, dock, charts, editors), AccessKit, AI control protocol, pixel-exact styling |
| Slint | declarative `.slint` DSL with Rust glue | most widgets out of the box, compiler for the DSL, live preview, embedded targets, commercial support | everything is plain Rust (no second language), huge lists and editors, video, deterministic testing harness |
| gpui (Zed) | entities plus elements styled like Tailwind | proven in a large editor, fast GPU renderer | headless tests and screenshots, a CPU reference renderer, IME and text input that work, AccessKit |

## A first application

The state, the messages that change it and the view made from it are plain Rust; the test at the end drives the same view without a window. `cargo run -p zelazo --features test --example counter` runs it.

```rust
use zelazo::{
    app::{App, Element, Space, Task, ViewCx},
    protocol::Server,
    shell::{ShellError, WindowOptions, run_app},
    widgets::{button, column, heading},
};

#[derive(Default)]
struct Counter {
    count: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Add,
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Add => self.count += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let count = heading("count", format!("Pressed {} times", self.count));
        let add = button(cx, "add", "Add one").on_press(Msg::Add);
        column(cx, "page", Space::Md, [count, add])
    }
}

fn main() -> Result<(), ShellError> {
    run_app(Counter::default(), WindowOptions::default(), Server::new)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use zelazo::test::Harness;

    use super::*;

    #[test]
    fn a_press_counts() {
        let mut h = Harness::new(Counter::default());
        h.click("add").unwrap();
        assert_eq!(h.text("count").as_deref(), Some("Pressed 1 times"));
        h.assert_clean();
    }
}
```

An application depends on the one crate `zelazo` (features in `crates/zelazo/Cargo.toml`) and has its tests turn on its `test` feature. What to do next, from the layout of a repository to mock data, is in `docs/BEST_PRACTICES.md`.

## Quick start

```sh
just setup                     # toolchains and cross targets (installs only what is missing)
just doctor                    # read-only check of the environment
just lint                      # formatting, clippy fixes, clippy with warnings as errors
just test                      # all tests
just examples/list             # the example applications
just examples/run gallery      # every widget in one window
```

More commands (cross builds, aarch64 under qemu, real windows under Xvfb, benchmarks, screen comparison) are listed by `just --list` and described in `docs/WORKFLOW.md`.

## Documentation

- `docs/DECISIONS.md` design decisions, general rules and open decisions - start here.
- `docs/ARCHITECTURE.md` crates, data flow, formats, diagnostics, determinism.
- `docs/BEST_PRACTICES.md` how to build and structure an application.
- `docs/WORKFLOW.md` everyday commands, adding a widget, a diagnostic code or a theme token.
- `docs/PROTOCOL.md` the control protocol; `docs/DEBUGGING.md` driving a running application, finding bugs, and keeping screens from regressing (pixels, tree and frame numbers).
- `docs/COMPARISONS.md` comparison with other toolkits and a feature matrix; `docs/results/` measurements; `docs/TODO.md` open work.
- `docs/MIGRATION_FROM_SLINT.md` and `docs/MIGRATION_FROM_EGUI.md` moving an existing application from Slint, egui (and iced, Qt) to zelazo.
- `docs/EXTERNAL_DEPS.md` problems in external dependencies.
- `spikes/` the toolkit measurements the design is based on (separate cargo projects, outside the workspace).
