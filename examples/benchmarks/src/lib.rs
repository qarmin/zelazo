//! Benchmarks in a real window: each scenario runs for a few seconds while a driver thread counts the frames the
//! window presents (through its own control socket) and turns the wheel where a scenario needs it; at the end the
//! frames a second and the paint times of every scenario are printed. Run it in debug and in release to compare.
//! The window shows only the page of one scenario, as the spikes do; Ctrl+PageDown and Ctrl+PageUp step through
//! the scenarios chosen (all of them when none is).

mod cases;
mod cli;
#[cfg(unix)]
mod driver;
mod scenes;
mod spike_data;
mod video;

use std::time::Duration;

use cases::Fixtures;
pub use cli::{USAGE, run};
pub use scenes::Scenario;
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx, WindowSpec};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size, WindowId};
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, apply_input};

/// The window the benchmarks run in, the same on every machine and the same as the spikes'.
pub const WINDOW: (u32, u32) = (1600, 900);
/// The window `two_windows` opens besides the main one.
pub const SECOND: WindowId = WindowId(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Step(Step),
    /// A tick of the clock chain started when the scenario numbered by it was shown; older chains end.
    Tick(u64),
    /// A key or text typed into the editor of `editor_typing`.
    Edit(EditorInput),
    Ignore,
}

pub struct Bench {
    scenario: Scenario,
    tick: u64,
    scenarios: Vec<Scenario>,
    at: usize,
    shown: u64,
    height: f32,
    fixtures: Fixtures,
    /// The editor `editor_typing` types into: a copy of the long file made when the scenario first shows.
    typed: Option<Editor>,
}

impl Bench {
    /// Shows the first of `scenarios` (of all when empty) on a page `height` high.
    pub fn new(scenarios: &[Scenario], height: f32) -> Self {
        let scenarios = if scenarios.is_empty() {
            Scenario::ALL.to_vec()
        } else {
            scenarios.to_vec()
        };
        Self {
            scenario: scenarios.first().copied().unwrap_or(Scenario::Idle),
            tick: 0,
            scenarios,
            at: 0,
            shown: 0,
            height,
            fixtures: Fixtures::default(),
            typed: None,
        }
    }

    /// The message that starts the clock of the first scenario.
    pub const fn start(&self) -> Msg {
        Msg::Tick(self.shown)
    }

    fn step(&mut self, step: Step) -> Task<Msg> {
        let count = self.scenarios.len();
        self.at = match step {
            Step::Next => (self.at + 1) % count,
            Step::Previous => (self.at + count - 1) % count,
        };
        self.scenario = self.scenarios.get(self.at).copied().unwrap_or(self.scenario);
        self.tick = 0;
        self.shown += 1;
        if self.scenario.typing().is_some() && self.typed.is_none() {
            self.typed = Some(self.fixtures.editor().clone());
        }
        if self.scenario.animated() {
            tick(self.shown)
        } else {
            Task::none()
        }
    }
}

/// The next tick as soon as the clock allows: an animated scenario asks for a new frame all the time.
fn tick(shown: u64) -> Task<Msg> {
    Task::after(Duration::from_millis(1), Msg::Tick(shown))
}

fn shortcut(key: Key, modifiers: Modifiers) -> Option<Msg> {
    match (key, modifiers) {
        (Key::PageDown, Modifiers::CTRL) => Some(Msg::Step(Step::Next)),
        (Key::PageUp, Modifiers::CTRL) => Some(Msg::Step(Step::Previous)),
        _ => None,
    }
}

impl App for Bench {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Step(step) => return self.step(step),
            Msg::Tick(shown) if shown == self.shown && self.scenario.animated() => {
                self.tick += 1;
                return tick(shown);
            }
            Msg::Edit(input) => {
                if let Some(editor) = &mut self.typed {
                    apply_input(editor, input);
                }
            }
            Msg::Tick(_) | Msg::Ignore => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container("bench")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .on_shortcut(shortcut)
            .child(scenes::view(
                cx,
                self.scenario,
                self.tick,
                (&self.fixtures, self.typed.as_ref()),
                self.height,
            ))
    }

    fn windows(&self) -> Vec<WindowSpec> {
        if self.scenario == Scenario::TwoWindows {
            vec![WindowSpec::new(SECOND, "Second window", 800, 600)]
        } else {
            Vec::new()
        }
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("second")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                ..LayoutStyle::default()
            })
            .child(scenes::boxes(self.tick))
    }
}

#[cfg(test)]
mod tests {
    use zelazo_test::{Harness, Selector};

    use super::*;

    #[test]
    fn the_window_starts_on_the_first_scenario_and_ctrl_page_keys_step_through_the_chosen_ones() {
        let chosen = [Scenario::Idle, Scenario::Video2160p30, Scenario::Idle];
        let mut harness = Harness::new(Bench::new(&chosen, 900.0)).size(1600, 900);
        let shown = |harness: &mut Harness<Bench>, scenario: Scenario| {
            harness.resolve(Selector::key(&scenario.page())).unwrap();
        };
        shown(&mut harness, Scenario::Idle);
        harness.resolve(Selector::key("scenario-idle")).unwrap_err();
        for expected in [Scenario::Video2160p30, Scenario::Idle, Scenario::Idle] {
            harness.press_key(Key::PageDown, Modifiers::CTRL).unwrap();
            shown(&mut harness, expected);
        }
        harness.press_key(Key::PageUp, Modifiers::CTRL).unwrap();
        shown(&mut harness, Scenario::Idle);
        harness.press_key(Key::PageUp, Modifiers::CTRL).unwrap();
        shown(&mut harness, Scenario::Video2160p30);
    }

    #[test]
    fn editor_typing_types_into_its_own_copy_of_the_long_file() {
        let mut harness = Harness::new(Bench::new(&[Scenario::Idle, Scenario::EditorTyping], 900.0)).size(1600, 900);
        harness.press_key(Key::PageDown, Modifiers::CTRL).unwrap();
        let key = Scenario::EditorTyping.typing().unwrap();
        harness.type_text(key, "x").unwrap();
        let typed = harness.app().typed.as_ref().unwrap().text();
        assert!(typed.starts_with('x'), "{:?}", typed.get(..20));
        assert_eq!(typed.len(), harness.app().fixtures.editor().text().len() + 1);
        harness.press_key(Key::Backspace, Modifiers::NONE).unwrap();
        assert_eq!(
            harness.app().typed.as_ref().unwrap().text().len(),
            harness.app().fixtures.editor().text().len()
        );
    }
}
