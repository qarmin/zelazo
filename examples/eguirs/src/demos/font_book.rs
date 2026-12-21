use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_widgets::{ElementExt, button, column, label, muted, row_wrap, text_input, virtual_list};

const RANGES: [std::ops::RangeInclusive<u32>; 6] = [
    0x21..=0x7e,
    0xa1..=0xff,
    0x391..=0x3c9,
    0x410..=0x44f,
    0x2190..=0x21ff,
    0x2200..=0x22ff,
];
const PER_ROW: usize = 12;
const CELL: f32 = 32.0;
const LIST_HEIGHT: f32 = 260.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Filter(String),
    ClearFilter,
    Copy(char),
}

#[derive(Default)]
pub struct State {
    filter: String,
    copied: Option<char>,
}

impl State {
    fn glyphs(&self) -> Vec<char> {
        let filter = self.filter.to_lowercase();
        RANGES
            .iter()
            .cloned()
            .flatten()
            .filter_map(char::from_u32)
            .filter(|chr| {
                filter.is_empty() || format!("{:x}", u32::from(*chr)).contains(&filter) || chr.to_string() == filter
            })
            .collect()
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Filter(filter) => self.filter = filter,
            Msg::ClearFilter => self.filter.clear(),
            Msg::Copy(chr) => {
                self.copied = Some(chr);
                return Task::copy_to_clipboard(chr.to_string());
            }
        }
        Task::none()
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let glyphs = self.glyphs();
        let list = virtual_list(cx, "fb-list", "Characters", glyphs.len().div_ceil(PER_ROW), CELL)
            .height(LIST_HEIGHT)
            .of_items(PER_ROW, glyphs.len())
            .build(|index| {
                row_wrap(
                    cx,
                    &format!("fb-row-{index}"),
                    Space::Xs,
                    glyphs.iter().skip(index * PER_ROW).take(PER_ROW).map(|&chr| {
                        button(cx, format!("fb-{:x}", u32::from(chr)), chr.to_string())
                            .ghost()
                            .on_press(Msg::Copy(chr))
                    }),
                )
            });
        let status = self.copied.map_or_else(
            || format!("{} characters; click one to copy it", glyphs.len()),
            |chr| format!("{} characters; copied {chr} (U+{:04X})", glyphs.len(), u32::from(chr)),
        );
        column(
            cx,
            "font-book",
            Space::Sm,
            [
                row_wrap(
                    cx,
                    "fb-filter-row",
                    Space::Sm,
                    [
                        label("fb-filter-label", "Filter (a character or a hex code):"),
                        text_input(cx, "fb-filter", "Filter", self.filter.clone())
                            .build()
                            .on_input(Msg::Filter),
                        button(cx, "fb-clear", "Clear").on_press(Msg::ClearFilter),
                    ],
                ),
                muted("fb-status", status),
                list,
            ],
        )
    }
}
