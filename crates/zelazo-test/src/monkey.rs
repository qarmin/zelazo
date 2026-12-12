//! Random input: whatever a pointer and a keyboard do, no frame may report an error or differ from the frame made
//! from scratch (the harness compares the kept layout, scene and repaint in every frame).

use zelazo_app::{Key, Modifiers};
use zelazo_ir::{Code, Severity};
use zelazo_theme::Theme;

use crate::harness::HarnessCore;
use crate::random::Random;
use crate::selector::Selector;

const KEYS: [Key; 18] = [
    Key::Tab,
    Key::Enter,
    Key::Space,
    Key::Escape,
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Backspace,
    Key::Delete,
    Key::Char('a'),
    Key::Char('ż'),
    // With Ctrl: undo and redo in a text field.
    Key::Char('z'),
    Key::Char('y'),
];

const MODIFIERS: [Modifiers; 4] = [Modifiers::NONE, Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL];

impl HarnessCore {
    /// Does `steps` random things a person could do (clicks, hovers, the wheel, keys, drags, pinches, waiting, resizing, a
    /// new theme), the same ones for the same `seed`. `Err` tells the first step after which a frame reported an
    /// error, a stale memory or a repaint that differs from a full render, with the steps that led to it.
    pub fn monkey(&mut self, seed: u64, steps: usize) -> Result<(), String> {
        let themes: Vec<Theme> = zelazo_theme::Builtin::ALL
            .iter()
            .map(|which| Theme::builtin(*which))
            .collect();
        self.monkey_in(seed, steps, &themes)
    }

    /// `monkey` for an application with tokens of its own: the themes it can be shown in, none to keep the one set.
    pub fn monkey_in(&mut self, seed: u64, steps: usize, themes: &[Theme]) -> Result<(), String> {
        let mut random = Random::new(seed);
        let mut done = Vec::new();
        for step in 0..steps {
            done.push(self.monkey_step(&mut random, themes));
            let wrong: Vec<_> = self
                .diagnostics()
                .unwrap_or_default()
                .iter()
                .filter(|found| {
                    found.severity == Severity::Error || matches!(found.code, Code::StaleMemory | Code::RepaintMismatch)
                })
                .cloned()
                .collect();
            if !wrong.is_empty() {
                let last: Vec<&String> = done.iter().rev().take(12).collect();
                return Err(format!(
                    "seed {seed} step {step}: {wrong:?}\nlast actions, newest first: {last:#?}"
                ));
            }
        }
        Ok(())
    }

    /// A call the harness refuses (a click on nothing, a key nobody takes) is fine.
    pub(crate) fn monkey_step(&mut self, random: &mut Random, themes: &[Theme]) -> String {
        let window = self.window();
        let (x, y) = random.point(window);
        let at = Selector::Point(x, y);
        match random.below(20) {
            0..=5 => {
                drop(self.click(at));
                format!("click {x},{y}")
            }
            6 | 7 => {
                drop(self.hover(at));
                format!("hover {x},{y}")
            }
            8 | 9 => {
                let delta = random.below(400) as f32 - 200.0;
                let (dx, dy) = if random.below(4) == 0 {
                    (delta, 0.0)
                } else {
                    (0.0, delta)
                };
                drop(self.scroll_at(x, y, dx, dy));
                format!("wheel {dx},{dy} at {x},{y}")
            }
            10..=12 => {
                let key = random.pick(&KEYS).unwrap_or(Key::Tab);
                let modifiers = random.pick(&MODIFIERS).unwrap_or(Modifiers::NONE);
                drop(self.press_key(key, modifiers));
                format!("key {key:?} {modifiers:?}")
            }
            13 => {
                drop(self.context_click(at));
                format!("right click {x},{y}")
            }
            14 | 15 => {
                let (to_x, to_y) = random.point(window);
                drop(self.drag(at, Selector::Point(to_x, to_y)));
                format!("drag {x},{y} to {to_x},{to_y}")
            }
            16 if random.below(2) == 0 => {
                drop(self.double_click(at));
                format!("double click {x},{y}")
            }
            16 => {
                let scale = random.pick(&[0.5, 0.8, 1.25, 2.0]).unwrap_or(2.0);
                drop(self.pinch(at, scale));
                format!("pinch {scale} at {x},{y}")
            }
            17 => {
                let milliseconds = random.pick(&[16, 120, 600, 2000]).unwrap_or(16);
                self.advance(milliseconds);
                format!("wait {milliseconds} ms")
            }
            18 => {
                let (width, height) = (360 + random.below(640), 300 + random.below(500));
                self.resize(width, height);
                format!("resize {width}x{height}")
            }
            _ => {
                let count = u32::try_from(themes.len()).unwrap_or(u32::MAX);
                let Some(theme) = usize::try_from(random.below(count))
                    .ok()
                    .and_then(|index| themes.get(index))
                else {
                    return "no theme to set".to_owned();
                };
                self.set_theme(theme.clone());
                format!("theme {}", theme.name)
            }
        }
    }
}
