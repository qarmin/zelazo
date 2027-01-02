mod choice;
mod days;

use std::{ops::RangeBounds, sync::Arc};

use zelazo_app::{Element, Space, ViewCx};
use zelazo_behavior::{Date, MONTH_NAMES, Weekday};
use zelazo_ir::{
    Align, Dimension, Display, Edges, FlexDirection, Grid, Justify, LayoutStyle, NodeKey, Size, State, Track,
    tokens::{color, radius},
};

pub use self::choice::date_key;
use self::choice::{Choice, YEAR};
use crate::{
    button::{ButtonKind, button},
    direction::{backward, far_backward, far_onward, onward},
    icons::{Glyph, glyph},
    style::boxed,
};

/// The side of a day in the theme's own size of text; a user's larger text makes it larger.
pub const DAY_CELL: f32 = 32.0;
const DAY_GAP: f32 = 2.0;
const MONTH_GLYPH: f32 = 16.0;
/// How wide an arrow is for its height where there are two on each side, which leaves room for the longest month.
const NARROW: f32 = 0.8;

/// What the user did to a date picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateInput {
    /// A day was pressed or reached with the keys; the month shown follows it.
    Pick(Date),
    /// The arrows of the month and the year: show the month of this date, keep the selection.
    ShowMonth(Date),
    /// Enter or Space on the selected day, or a double click.
    Activate(Date),
}

/// The selected day and the month on show, for applications that keep nothing better.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatePickerState {
    pub selected: Option<Date>,
    /// The first day of the month on show.
    pub shown: Date,
}

impl DatePickerState {
    pub fn new(shown: Date) -> Self {
        Self {
            selected: None,
            shown: shown.first_of_month(),
        }
    }

    /// Returns the day that was activated, if any.
    pub fn apply(&mut self, input: DateInput) -> Option<Date> {
        match input {
            DateInput::Pick(date) => {
                self.selected = Some(date);
                self.shown = date.first_of_month();
                None
            }
            DateInput::ShowMonth(date) => {
                self.shown = date.first_of_month();
                None
            }
            DateInput::Activate(date) => {
                self.selected = Some(date);
                self.shown = date.first_of_month();
                Some(date)
            }
        }
    }
}

type OnInput<Msg> = Arc<dyn Fn(DateInput) -> Msg + Send + Sync>;

#[derive(Clone, Copy)]
enum Arrow {
    PreviousMonth,
    NextMonth,
    PreviousYear,
    NextYear,
}

impl Arrow {
    /// What its key ends with and what it is called.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::PreviousMonth => ("previous", "Previous month"),
            Self::NextMonth => ("next", "Next month"),
            Self::PreviousYear => ("previous-year", "Previous year"),
            Self::NextYear => ("next-year", "Next year"),
        }
    }

    fn months(self) -> i32 {
        match self {
            Self::PreviousMonth => -1,
            Self::NextMonth => 1,
            Self::PreviousYear => -YEAR,
            Self::NextYear => YEAR,
        }
    }

    fn glyph(self, cx: &ViewCx) -> Glyph {
        match self {
            Self::PreviousMonth => backward(cx),
            Self::NextMonth => onward(cx),
            Self::PreviousYear => far_backward(cx),
            Self::NextYear => far_onward(cx),
        }
    }
}

/// A month calendar: arrows change the month, the days are one focus target that the pointer and the keys move
/// through. Stateless; see [`DatePickerState`].
pub struct DatePicker<'a> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    shown: Date,
    selected: Option<Date>,
    today: Option<Date>,
    week_start: Weekday,
    year_arrows: bool,
    choice: Choice,
    notes: Option<Box<dyn Fn(Date) -> Option<String> + 'a>>,
    week_numbers: bool,
    days_around: bool,
    disabled: bool,
}

pub fn date_picker(cx: &ViewCx, key: impl Into<String>, name: impl Into<String>, shown: Date) -> DatePicker<'_> {
    DatePicker {
        cx,
        key: key.into(),
        name: name.into(),
        shown: shown.first_of_month(),
        selected: None,
        today: None,
        week_start: Weekday::default(),
        year_arrows: false,
        choice: Choice::default(),
        notes: None,
        week_numbers: false,
        days_around: false,
        disabled: false,
    }
}

impl<'a> DatePicker<'a> {
    #[must_use]
    pub fn selected(mut self, date: Option<Date>) -> Self {
        self.selected = date;
        self
    }

    /// Marks this day; given by the application so that pictures and tests do not depend on the clock.
    #[must_use]
    pub fn today(mut self, date: Date) -> Self {
        self.today = Some(date);
        self
    }

    /// The first day of a week: Monday, unless the application says otherwise (Sunday in the United States, Saturday in
    /// Egypt).
    #[must_use]
    pub fn week_start(mut self, day: Weekday) -> Self {
        self.week_start = day;
        self
    }

    /// Arrows that go by a year too, for days far from the month on show (a date of birth).
    #[must_use]
    pub fn year_arrows(mut self) -> Self {
        self.year_arrows = true;
        self
    }

    /// Only these days can be picked (`first..=last`, `first..`, `..=last`): the others look disabled, the keys stop at the
    /// ends and the arrows at the months of the ends.
    #[must_use]
    pub fn range(mut self, range: impl RangeBounds<Date>) -> Self {
        self.choice.set_range(&range);
        self
    }

    /// Only the days for which this holds can be picked, of those in the [`range`](Self::range): the others (weekends, days
    /// booked already) look disabled and the keys pass over them.
    #[must_use]
    pub fn available(mut self, available: impl Fn(Date) -> bool + Send + Sync + 'static) -> Self {
        self.choice.set_available(available);
        self
    }

    /// What is on a day (`2 meetings`): one with a note has a dot under its number, and a screen reader says the note after
    /// the date.
    #[must_use]
    pub fn notes(mut self, notes: impl Fn(Date) -> Option<String> + 'a) -> Self {
        self.notes = Some(Box::new(notes));
        self
    }

    /// The number of each week by ISO 8601 beside it.
    #[must_use]
    pub fn week_numbers(mut self) -> Self {
        self.week_numbers = true;
        self
    }

    /// The days of the months before and after in the places this month leaves free, in muted ink; a press on one goes to its
    /// month. Every month then takes six weeks, so the height stays.
    #[must_use]
    pub fn days_around(mut self) -> Self {
        self.days_around = true;
        self
    }

    /// A disabled picker looks muted and ignores the pointer and the keys.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn arrow<Msg: Clone + 'static>(&self, arrow: Arrow, on_input: &OnInput<Msg>) -> Element<Msg> {
        let (id, name) = arrow.names();
        let to = self.choice.month(self.shown, arrow.months());
        let key = format!("{}-{id}", self.key);
        button(self.cx, key.as_str(), name)
            .kind(ButtonKind::Secondary)
            .disabled(self.disabled || to.is_none())
            .icon_only(glyph(&format!("{key}-mark"), arrow.glyph(self.cx), MONTH_GLYPH))
            .map_node(|mut node| {
                if self.year_arrows {
                    (node.layout.padding.left, node.layout.padding.right) = (0.0, 0.0);
                    node.layout.min_size.width = Dimension::Px(self.cx.controls().height * NARROW);
                }
                node
            })
            .on_press(on_input(DateInput::ShowMonth(to.unwrap_or(self.shown))))
    }

    /// The arrows on one side of the month and the year on show.
    fn arrows<Msg: Clone + 'static>(&self, id: &str, arrows: [Arrow; 2], on_input: &OnInput<Msg>) -> Element<Msg> {
        let shown = arrows
            .into_iter()
            .filter(|arrow| self.year_arrows || arrow.months().abs() < YEAR);
        Element::container(NodeKey::joined(&self.key, id))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: self.cx.space(Space::Xs),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(shown.map(|arrow| self.arrow(arrow, on_input)))
    }

    fn day_cell(&self) -> f32 {
        self.cx.beside_text(DAY_CELL)
    }

    fn header<Msg: Clone + 'static>(&self, on_input: &OnInput<Msg>) -> Element<Msg> {
        let month = MONTH_NAMES
            .get(usize::from(self.shown.month).wrapping_sub(1))
            .copied()
            .unwrap_or_default();
        let day = self.day_cell();
        let width = if self.week_numbers {
            grid_width(day) + DAY_GAP + day
        } else {
            grid_width(day)
        };
        Element::container(NodeKey::joined(&self.key, "-header"))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                align_items: Align::Center,
                justify: Justify::SpaceBetween,
                min_size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .with_children([
                self.arrows("-back", [Arrow::PreviousYear, Arrow::PreviousMonth], on_input),
                Element::text(
                    NodeKey::joined(&self.key, "-title"),
                    format!("{month} {}", self.shown.year),
                ),
                self.arrows("-onward", [Arrow::NextMonth, Arrow::NextYear], on_input),
            ])
    }

    pub fn build<Msg: Clone + 'static>(
        self,
        on_input: impl Fn(DateInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: OnInput<Msg> = Arc::new(on_input);
        let (header, weekdays) = (self.header(&on_input), self.weekdays());
        let days = self.days(on_input);
        let body = if self.week_numbers {
            vec![header, self.beside_week_numbers(weekdays, days)]
        } else {
            vec![header, weekdays, days]
        };
        Element::container(self.key.as_str())
            .named(self.name.clone())
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Sm),
                padding: Edges::all(self.cx.space(Space::Sm)),
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::MD))
            .with_children(body)
    }
}

fn grid_width(day: f32) -> f32 {
    7.0 * day + 6.0 * DAY_GAP
}

/// Seven columns as wide as a `day`; rows of `row` height, as many as needed.
fn grid_style(day: f32, row: Track) -> LayoutStyle {
    LayoutStyle {
        display: Display::Grid,
        grid: Grid {
            columns: vec![Track::Px(day); 7],
            auto_rows: vec![row],
            ..Grid::default()
        }
        .into(),
        gap: DAY_GAP,
        size: Size {
            width: Dimension::Px(grid_width(day)),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("a real day")
    }

    #[test]
    fn picking_a_day_shows_its_month_and_activating_returns_it() {
        let mut state = DatePickerState::new(date(2026, 11, 13));
        assert_eq!(state.shown, date(2026, 11, 1));
        state.apply(DateInput::Pick(date(2026, 12, 2)));
        assert_eq!(
            (state.selected, state.shown),
            (Some(date(2026, 12, 2)), date(2026, 12, 1))
        );
        state.apply(DateInput::ShowMonth(date(2027, 3, 9)));
        assert_eq!(
            (state.selected, state.shown),
            (Some(date(2026, 12, 2)), date(2027, 3, 1))
        );
        assert_eq!(
            state.apply(DateInput::Activate(date(2027, 3, 4))),
            Some(date(2027, 3, 4))
        );
    }
}
