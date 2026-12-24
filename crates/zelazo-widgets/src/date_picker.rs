use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Display, Edges, FlexDirection, Grid, Justify, LayoutStyle, NodeKey, Overflow, Role, Shown, Size,
    State, Style, Token, Track, WritingDirection,
    tokens::{color, radius},
};

use crate::{
    button::{ButtonKind, button},
    date::{Date, MONTH_NAMES, WEEKDAY_NAMES, Weekday, days_in_month},
    direction::{backward, far_backward, far_onward, grid_cell, onward, start},
    icons::{Glyph, glyph},
    style::{boxed, token},
};

pub const DAY_CELL: f32 = 32.0;
const DAY_GAP: f32 = 2.0;
const MONTH_GLYPH: f32 = 16.0;
/// How wide an arrow is for its height where there are two on each side, which leaves room for the longest month.
const NARROW: f32 = 0.8;
/// In a year.
const MONTHS: i32 = 12;
const GRID_WIDTH: f32 = 7.0 * DAY_CELL + 6.0 * DAY_GAP;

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

/// The day a key moves to from `from`, or `None` for keys the picker leaves alone. Shift with a page key goes by a year.
pub fn date_key(key: Key, modifiers: Modifiers, from: Date) -> Option<Date> {
    if modifiers == Modifiers::SHIFT {
        return match key {
            Key::PageUp => Some(from.add_months(-MONTHS)),
            Key::PageDown => Some(from.add_months(MONTHS)),
            _ => None,
        };
    }
    if modifiers != Modifiers::NONE {
        return None;
    }
    let last = days_in_month(from.year, from.month);
    Some(match key {
        Key::Left => from.add_days(-1),
        Key::Right => from.add_days(1),
        Key::Up => from.add_days(-7),
        Key::Down => from.add_days(7),
        Key::PageUp => from.add_months(-1),
        Key::PageDown => from.add_months(1),
        Key::Home => from.first_of_month(),
        Key::End => Date { day: last, ..from },
        _ => return None,
    })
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
            Self::PreviousYear => -MONTHS,
            Self::NextYear => MONTHS,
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
        disabled: false,
    }
}

impl DatePicker<'_> {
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

    /// A disabled picker looks muted and ignores the pointer and the keys.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn arrow<Msg: Clone + 'static>(&self, arrow: Arrow, on_input: &OnInput<Msg>) -> Element<Msg> {
        let (id, name) = arrow.names();
        let key = format!("{}-{id}", self.key);
        button(self.cx, key.as_str(), name)
            .kind(ButtonKind::Secondary)
            .disabled(self.disabled)
            .icon_only(glyph(&format!("{key}-mark"), arrow.glyph(self.cx), MONTH_GLYPH))
            .map_node(|mut node| {
                if self.year_arrows {
                    (node.layout.padding.left, node.layout.padding.right) = (0.0, 0.0);
                    node.layout.min_size.width = Dimension::Px(self.cx.controls().height * NARROW);
                }
                node
            })
            .on_press(on_input(DateInput::ShowMonth(self.shown.add_months(arrow.months()))))
    }

    /// The arrows on one side of the month and the year on show.
    fn arrows<Msg: Clone + 'static>(&self, id: &str, arrows: [Arrow; 2], on_input: &OnInput<Msg>) -> Element<Msg> {
        let shown = arrows
            .into_iter()
            .filter(|arrow| self.year_arrows || arrow.months().abs() < MONTHS);
        Element::container(NodeKey::joined(&self.key, id))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: self.cx.space(Space::Xs),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(shown.map(|arrow| self.arrow(arrow, on_input)))
    }

    fn header<Msg: Clone + 'static>(&self, on_input: &OnInput<Msg>) -> Element<Msg> {
        let month = MONTH_NAMES
            .get(usize::from(self.shown.month).wrapping_sub(1))
            .copied()
            .unwrap_or_default();
        Element::container(NodeKey::joined(&self.key, "-header"))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                align_items: Align::Center,
                justify: Justify::SpaceBetween,
                min_size: Size {
                    width: Dimension::Px(GRID_WIDTH),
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
        let weekdays = WEEKDAY_NAMES
            .iter()
            .zip(Weekday::ALL)
            .enumerate()
            .map(|(index, (name, day))| {
                let place = usize::from(day.after(self.week_start));
                Element::container(NodeKey::formatted(format_args!("{}-weekday-{index}", self.key)))
                    .layout(LayoutStyle {
                        justify: Justify::Center,
                        grid: grid_cell(self.cx, place, WEEKDAY_NAMES.len()).into(),
                        ..LayoutStyle::default()
                    })
                    .child(
                        Element::text(
                            NodeKey::formatted(format_args!("{}-weekday-{index}-name", self.key)),
                            *name,
                        )
                        .style(Style {
                            foreground: Some(token(color::ON_SURFACE_MUTED)),
                            ..Style::default()
                        }),
                    )
            });
        let weekday_row = Element::container(NodeKey::joined(&self.key, "-weekdays"))
            .layout(grid_style(Track::Auto))
            .with_children(weekdays);
        Element::container(self.key.as_str())
            .named(self.name.clone())
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Sm),
                padding: Edges::all(self.cx.space(Space::Sm)),
                align_items: start(self.cx),
                ..LayoutStyle::default()
            })
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::MD))
            .child(self.header(&on_input))
            .child(weekday_row)
            .child(self.days(on_input))
    }

    fn days<Msg: 'static>(&self, on_input: OnInput<Msg>) -> Element<Msg> {
        let (shown, selected) = (self.shown, self.selected);
        let length = days_in_month(shown.year, shown.month);
        let offset = shown.weekday().after(self.week_start);
        let step = DAY_CELL + DAY_GAP;
        let days_key = NodeKey::joined(&self.key, "-days");
        let touched = self.touched_day(days_key.as_str(), step, offset, length);
        let cell = |day: u8| {
            let date = Date { day, ..shown };
            let picked = selected == Some(date);
            let mut style = if picked {
                boxed(color::ACCENT, None, radius::SM)
            } else {
                boxed(color::SURFACE, None, radius::SM)
            };
            if self.today == Some(date) {
                style.border = Some(token(color::ACCENT));
            }
            if let Some((_, shown)) = touched.filter(|&(touched, _)| touched == day) {
                style = style.shown_as(shown);
            }
            Element::container(NodeKey::formatted(format_args!("{}-day-{day}", self.key)))
                .role(Role::Cell)
                .named(date.to_string())
                .state(State {
                    selected: picked,
                    ..State::default()
                })
                .layout(LayoutStyle {
                    align_items: Align::Center,
                    justify: Justify::Center,
                    grid: grid_cell(self.cx, weekday_index(offset, day), WEEKDAY_NAMES.len()).into(),
                    ..LayoutStyle::default()
                })
                .style(style)
                .child(
                    Element::text(
                        NodeKey::formatted(format_args!("{}-label-{day}", self.key)),
                        day.to_string(),
                    )
                    .style(Style {
                        foreground: picked.then(|| Token::new(color::ON_ACCENT)),
                        ..Style::default()
                    }),
                )
        };
        let weeks = (0..6u8).map_while(|week| {
            let first = (week * 7).saturating_sub(offset) + 1;
            let end = (week * 7 + 7 - offset).min(length);
            (first <= length).then(|| {
                Element::new(NodeKey::formatted(format_args!("{}-week-{week}", self.key)), Role::Row)
                    .layout(grid_style(Track::Px(DAY_CELL)))
                    .with_children((first..=end).map(cell))
            })
        });
        let (press_input, key_input) = (Arc::clone(&on_input), on_input);
        let days = Element::new(days_key, Role::Table)
            .named(format!("{} days", self.name))
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            // Clipping puts the focus ring over the days, which reach to the edge.
            .layout(LayoutStyle {
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                direction: FlexDirection::Column,
                gap: DAY_GAP,
                ..LayoutStyle::default()
            })
            .with_children(weeks);
        if self.disabled {
            return days;
        }
        let (along, direction, today) = (self.along(), self.cx.direction(), self.today);
        days.on_pointer_down(move |press| {
            let day = day_at(along(press.x), press.y, step, offset, length);
            press_input(match day.map(|day| Date { day, ..shown }) {
                Some(date) if press.clicks == 2 => DateInput::Activate(date),
                Some(date) => DateInput::Pick(date),
                // A place of the grid without a day: nothing changes.
                None => DateInput::ShowMonth(shown),
            })
        })
        .on_key(move |key, modifiers| {
            let on_show = |date: &Date| date.first_of_month() == shown;
            let picked = selected.filter(on_show);
            let input = match (key, picked) {
                (Key::Enter | Key::Space, _) if modifiers == Modifiers::NONE => DateInput::Activate(picked?),
                (_, Some(from)) => DateInput::Pick(date_key(key.along_text(direction), modifiers, from)?),
                (_, None) => DateInput::Pick(first_reached(key, modifiers, today.filter(on_show).unwrap_or(shown))?),
            };
            Some(key_input(input))
        })
    }

    /// How far a point `x` from the left of the days is from where the week begins.
    fn along(&self) -> impl Fn(f32) -> f32 + Send + Sync + use<> {
        let direction = self.cx.direction();
        move |x| match direction {
            WritingDirection::Ltr => x,
            WritingDirection::Rtl => GRID_WIDTH - x,
        }
    }

    /// The day under the pointer and whether a press is down on it; the days do not hear the pointer, their grid does.
    fn touched_day(&self, days_key: &str, step: f32, offset: u8, length: u8) -> Option<(u8, Shown)> {
        if self.disabled {
            return None;
        }
        let (x, y) = self.cx.pointer_over(days_key)?;
        let day = day_at(self.along()(x), y, step, offset, length)?;
        let shown = if self.cx.is_pressed(days_key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((day, shown))
    }
}

/// The day a key goes to in a month without a selected one: an arrow comes to `entry` instead of going on from there.
fn first_reached(key: Key, modifiers: Modifiers, entry: Date) -> Option<Date> {
    let to = date_key(key, modifiers, entry)?;
    let arrow = matches!(key, Key::Left | Key::Right | Key::Up | Key::Down);
    Some(if arrow { entry } else { to })
}

/// The place of a day in its week, from the start of the week, in a month that starts `offset` days into one.
fn weekday_index(offset: u8, day: u8) -> usize {
    usize::from((offset + day - 1) % 7)
}

/// The day of the cell at a point of the days grid, if the point is on one.
fn day_at(x: f32, y: f32, step: f32, offset: u8, length: u8) -> Option<u8> {
    let (column, row) = ((x / step).floor(), (y / step).floor());
    if !(0.0..7.0).contains(&column) {
        return None;
    }
    let index = row * 7.0 + column - f32::from(offset);
    (index >= 0.0 && index < f32::from(length)).then(|| index as u8 + 1)
}

/// Seven columns of one cell width; rows of `row` height, as many as needed.
fn grid_style(row: Track) -> LayoutStyle {
    LayoutStyle {
        display: Display::Grid,
        grid: Grid {
            columns: vec![Track::Px(DAY_CELL); 7],
            auto_rows: vec![row],
            ..Grid::default()
        }
        .into(),
        gap: DAY_GAP,
        size: Size {
            width: Dimension::Px(GRID_WIDTH),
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
    fn keys_move_by_day_week_and_month_and_stay_real_days() {
        let from = date(2026, 1, 31);
        assert_eq!(date_key(Key::Right, Modifiers::NONE, from), Some(date(2026, 2, 1)));
        assert_eq!(date_key(Key::Down, Modifiers::NONE, from), Some(date(2026, 2, 7)));
        assert_eq!(date_key(Key::PageDown, Modifiers::NONE, from), Some(date(2026, 2, 28)));
        assert_eq!(date_key(Key::Home, Modifiers::NONE, from), Some(date(2026, 1, 1)));
        assert_eq!(
            date_key(Key::End, Modifiers::NONE, date(2024, 2, 3)),
            Some(date(2024, 2, 29))
        );
        assert_eq!(date_key(Key::Tab, Modifiers::NONE, from), None);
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
