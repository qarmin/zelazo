//! Random input: whatever a pointer and a keyboard do, no frame may report an error or differ from the frame made
//! from scratch (the harness compares the kept layout, scene and repaint in every frame).

use zelazo_app::{Key, Modifiers};
use zelazo_ir::{Code, Severity, WritingDirection};
use zelazo_theme::{TextAdvances, TextScale, Theme};

use crate::{harness::HarnessCore, random::Random, selector::Selector};

const KEYS: [Key; 21] = [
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
    // Copy, cut and paste.
    Key::Char('c'),
    Key::Char('x'),
    Key::Char('v'),
];

const DISPLAY_SCALES: [f32; 4] = [1.0, 1.25, 1.5, 1.75];
/// What the desktops offer for the size of text, and a smaller one.
const TEXT_SCALES: [f32; 5] = [1.0, 1.0, 1.25, 1.5, 0.8];

/// What an input method composes, step by step, and what it then puts in.
const COMPOSED: [&str; 4] = ["", "に", "にほん", "ż"];

const MODIFIERS: [Modifiers; 4] = [Modifiers::NONE, Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL];

impl HarnessCore {
    /// Does `steps` random things, the same ones for the same `seed`: what a person could do (clicks, hovers, the wheel,
    /// a finger, keys, an input method, drags, presses that are held or lost, pinches, waiting, resizing, leaving the window) and what the system may change under the application
    /// (the theme, the scale of the display, the size of text, the direction, another of its windows). `Err` tells the first step after which a frame reported
    /// an error, a stale memory or a repaint that differs from a full render, with the steps that led to it.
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

    fn resize_units(&mut self, width: f32, height: f32) {
        let pixels = |units: f32| (units * self.scale).round() as u32;
        self.resize(pixels(width), pixels(height));
    }

    /// What becomes of the window as a whole.
    fn monkey_window(&mut self, random: &mut Random) -> String {
        match random.below(8) {
            0 => {
                let windows = self.windows();
                let count = u32::try_from(windows.len()).unwrap_or(u32::MAX);
                let id = usize::try_from(random.below(count))
                    .ok()
                    .and_then(|index| windows.get(index))
                    .copied()
                    .unwrap_or_default();
                self.select_window(id);
                format!("window {id:?} of {count}")
            }
            1 => {
                let direction = random
                    .pick(&[WritingDirection::Ltr, WritingDirection::Rtl])
                    .unwrap_or_default();
                self.set_direction(direction);
                format!("direction {direction:?}")
            }
            2 => {
                let reduced = random.below(2) == 0;
                self.set_reduced_motion(reduced);
                format!("reduced motion: {reduced}")
            }
            other => {
                let focused = other % 2 == 0;
                self.set_window_focused(focused);
                format!("window focused: {focused}")
            }
        }
    }

    /// A call the harness refuses (a click on nothing, a key nobody takes) is fine.
    pub(crate) fn monkey_step(&mut self, random: &mut Random, themes: &[Theme]) -> String {
        let state = self.window_state();
        let window = (state.width.ceil() as u32, state.height.ceil() as u32);
        let (x, y) = random.point(window);
        let at = Selector::Point(x, y);
        match random.below(26) {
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
                self.resize_units(width as f32, height as f32);
                format!("resize {width}x{height}")
            }
            19 => {
                let scale = random.pick(&DISPLAY_SCALES).unwrap_or(1.0);
                // A window keeps its size in units when it comes to another display.
                self.set_scale(scale);
                self.resize_units(state.width, state.height);
                format!("display scale {scale}")
            }
            20 => {
                let scale = random.pick(&TEXT_SCALES).unwrap_or(1.0);
                self.set_text_scale(TextScale::new(scale).unwrap_or_default());
                format!("text scale {scale}")
            }
            21 => self.monkey_window(random),
            22 => {
                let text = random.pick(&COMPOSED).unwrap_or_default();
                if random.below(3) == 0 {
                    drop(self.ime_commit(text));
                    return format!("input method commits {text:?}");
                }
                drop(self.ime_preedit(text, Some((text.len(), text.len()))));
                format!("input method composes {text:?}")
            }
            23 => match random.below(4) {
                0 => {
                    drop(self.release(at));
                    format!("release {x},{y}")
                }
                1 => {
                    self.cancel_press();
                    "press taken away".to_owned()
                }
                2 => {
                    self.pointer_leave();
                    "pointer leaves the window".to_owned()
                }
                _ => {
                    drop(self.press_down(at));
                    format!("press held at {x},{y}")
                }
            },
            24 => {
                let finger = random.below(2) == 0;
                self.set_drag_scrolls(finger);
                format!("pointer is a finger: {finger}")
            }
            _ => {
                let count = u32::try_from(themes.len()).unwrap_or(u32::MAX);
                let Some(theme) = usize::try_from(random.below(count))
                    .ok()
                    .and_then(|index| themes.get(index))
                else {
                    return "no theme to set".to_owned();
                };
                let mut theme = theme.clone();
                let whole_pixels = random.below(4) == 0;
                if whole_pixels {
                    for typography in theme.typography.values_mut() {
                        typography.advances = TextAdvances::Pixel;
                    }
                }
                let done = format!("theme {}, advances on whole pixels: {whole_pixels}", theme.name);
                self.set_theme(theme);
                done
            }
        }
    }
}
