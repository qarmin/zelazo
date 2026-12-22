use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{SpinBoxState, SpinInput, button, column, label, muted, row_wrap, spin_box, virtual_list};

const ROWS: usize = 1_000_000;
const ROW_HEIGHT: f32 = 24.0;
const LIST_HEIGHT: f32 = 260.0;
const JUMP_RANGE: std::ops::RangeInclusive<i64> = 0..=(ROWS as i64 - 1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Jump(SpinInput),
    ScrollToRow,
    ToTop,
}

pub struct State {
    jump: SpinBoxState,
    request: u64,
    target: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            jump: SpinBoxState::new(500_000),
            request: 0,
            target: 0.0,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Jump(input) => drop(self.jump.apply(input, &JUMP_RANGE, 1)),
            Msg::ScrollToRow => {
                self.request += 1;
                self.target = self.jump.value as f64 * f64::from(ROW_HEIGHT);
            }
            Msg::ToTop => {
                self.request += 1;
                self.target = 0.0;
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "scrolling",
            Space::Sm,
            [
                muted(
                    "sc-note",
                    "A list of a million rows: only the rows in view exist as nodes.",
                ),
                row_wrap(
                    cx,
                    "sc-controls",
                    Space::Sm,
                    [
                        label("sc-row-label", "Row:"),
                        spin_box(cx, "sc-jump", "Row", &self.jump, JUMP_RANGE).build(Msg::Jump),
                        button(cx, "sc-go", "Scroll to row").on_press(Msg::ScrollToRow),
                        button(cx, "sc-top", "Top").on_press(Msg::ToTop),
                    ],
                ),
                virtual_list(cx, "sc-list", "A million rows", ROWS, ROW_HEIGHT)
                    .height(LIST_HEIGHT)
                    .scroll_to(self.request, self.target)
                    .build(|index| label(&format!("sc-row-{index}"), format!("This is row {index}"))),
            ],
        )
    }
}
