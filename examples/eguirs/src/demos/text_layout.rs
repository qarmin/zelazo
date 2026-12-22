use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Style, TextAlign, TextOverflow};
use zelazo_widgets::{ButtonKind, button, column, label, radio_group, row_wrap};

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur.";
const SPEECH: &str = "Mothers! Women! When the years pass by and the wounds of war are stanched; when the memory of the sad and bloody days dissipates in a present of liberty, of peace and of wellbeing, speak to your children. Tell them of these men of the International Brigades. - Dolores Ibarruri, 1938";
const ALIGNS: [(&str, TextAlign); 3] = [
    ("Left", TextAlign::Start),
    ("Center", TextAlign::Center),
    ("Right", TextAlign::End),
];
const OVERFLOWS: [(&str, TextOverflow); 3] = [
    ("Wrap", TextOverflow::Wrap),
    ("Ellipsis", TextOverflow::Ellipsis),
    ("Clip", TextOverflow::Clip),
];
const TEXTS: [&str; 2] = ["Lorem Ipsum", "La Pasionaria"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Align(usize),
    Overflow(usize),
    Text(usize),
}

#[derive(Default)]
pub struct State {
    align: usize,
    overflow: usize,
    text: usize,
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Align(align) => self.align = align,
            Msg::Overflow(overflow) => self.overflow = overflow,
            Msg::Text(text) => self.text = text,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let align = ALIGNS.get(self.align).map_or(TextAlign::Start, |(_, align)| *align);
        let overflow = OVERFLOWS
            .get(self.overflow)
            .map_or(TextOverflow::Wrap, |(_, overflow)| *overflow);
        let text = if self.text == 0 { LOREM } else { SPEECH };
        let aligns = ALIGNS.iter().enumerate().map(|(index, (name, _))| {
            let kind = if index == self.align {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(cx, format!("tl-align-{index}"), *name)
                .kind(kind)
                .on_press(Msg::Align(index))
        });
        column(
            cx,
            "text-layout",
            Space::Sm,
            [
                radio_group(
                    cx,
                    "tl-overflow",
                    "Overflow",
                    OVERFLOWS.map(|(name, _)| name),
                    Some(self.overflow),
                )
                .horizontal()
                .on_select(Msg::Overflow),
                row_wrap(cx, "tl-aligns", Space::Xs, aligns),
                radio_group(cx, "tl-text", "Text", TEXTS, Some(self.text))
                    .horizontal()
                    .on_select(Msg::Text),
                label("tl-text-body", text.to_owned())
                    .style(Style::default().text_align(align).text_overflow(overflow)),
            ],
        )
    }
}
