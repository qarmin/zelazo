use std::collections::VecDeque;

use zelazo_app::{Element, Key, Space, ViewCx};
use zelazo_ir::{
    Cursor, Edges, LayoutStyle, Role, Style,
    tokens::{color, radius},
};
use zelazo_widgets::{button, checkbox, column, label, muted, row_wrap};

use super::canvas::sized;

const MAX_ENTRIES: usize = 12;
const BOX: (f32, f32) = (360.0, 90.0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Event(String),
    Moves(bool),
    Clear,
}

#[derive(Default)]
pub struct State {
    history: VecDeque<(String, usize)>,
    include_moves: bool,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Event(summary) => {
                if let Some((last, count)) = self.history.back_mut().filter(|(last, _)| *last == summary) {
                    let _ = last;
                    *count += 1;
                } else {
                    self.history.push_back((summary, 1));
                    if self.history.len() > MAX_ENTRIES {
                        self.history.pop_front();
                    }
                }
            }
            Msg::Moves(include) => self.include_moves = include,
            Msg::Clear => self.history.clear(),
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut capture = Element::new("ih-capture", Role::Canvas)
            .layout(LayoutStyle {
                padding: Edges::all(cx.space(Space::Sm)),
                ..sized(BOX.0, BOX.1)
            })
            .style(Style {
                border: Some(color::BORDER.into()),
                radius: Some(radius::SM.into()),
                ..Style::default()
            })
            .cursor(Cursor::Crosshair)
            .named("Input capture")
            .on_pointer_down(|press| Msg::Event(format!("PointerDown {:?} clicks {}", press.button, press.clicks)))
            .on_drag(|drag| {
                Msg::Event(if drag.started {
                    "Drag started".to_owned()
                } else {
                    "Drag".to_owned()
                })
            })
            .on_context_menu(|_| Msg::Event("ContextMenu".to_owned()))
            .on_middle_press(|_| Msg::Event("MiddlePress".to_owned()))
            .on_nav_press(|press| Msg::Event(format!("NavPress {:?}", press.button)))
            .on_pinch(|pinch| Msg::Event(format!("Pinch x{:.2} turn {:.2}", pinch.scale, pinch.rotation)))
            .on_wheel(|wheel| Some(Msg::Event(format!("Wheel {:.0} {:.0}", wheel.dx, wheel.dy))))
            // Tab stays the way out of the box for a keyboard.
            .on_key(|key, modifiers| (key != Key::Tab).then(|| Msg::Event(format!("Key {key:?} {modifiers:?}"))))
            .on_text(|text| Msg::Event(format!("Text {text:?}")))
            .child(label(
                "ih-hint",
                "Click, drag, scroll or type here (the box takes the focus)",
            ));
        if self.include_moves {
            capture = capture.on_hover(|over| Msg::Event(format!("Hover {over}")));
        }
        let entries = self.history.iter().rev().enumerate().map(|(place, (summary, count))| {
            let text = if *count > 1 {
                format!("{summary}  x{count}")
            } else {
                summary.clone()
            };
            muted(&format!("ih-entry-{place}"), text)
        });
        column(
            cx,
            "input-history",
            Space::Sm,
            [
                label(
                    "ih-note",
                    "Shows the history of the input events the box below receives.",
                ),
                row_wrap(
                    cx,
                    "ih-controls",
                    Space::Sm,
                    [
                        checkbox(cx, "ih-moves", "Include hover events", self.include_moves).on_toggle(Msg::Moves),
                        button(cx, "ih-clear", "Clear").on_press(Msg::Clear),
                    ],
                ),
                capture,
                column(cx, "ih-history", Space::Xs, entries),
            ],
        )
    }
}
