use std::{fmt, sync::Arc};

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Display, Edges, FlexDirection, Grid, LayoutStyle, NodeKey, Role, State, Track,
    tokens::{color, radius},
};

use crate::{
    button::{ButtonKind, button},
    direction::{grid_cell, start},
    style::boxed,
};

const HOURS: u8 = 24;
/// How many hours stand in a row, the most that there is room for, and how many minutes: numbers that leave no row short.
const HOUR_COLUMNS: [usize; 5] = [8, 6, 4, 3, 2];
const MINUTE_COLUMNS: [usize; 4] = [6, 4, 3, 2];
const DEFAULT_MINUTE_STEP: u8 = 5;
const MINUTES: u8 = 60;
const CELL_WIDTH: f32 = 44.0;

/// A time of day in 24-hour form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
}

impl Time {
    pub fn new(hour: u8, minute: u8) -> Option<Self> {
        (hour < HOURS && minute < MINUTES).then_some(Self { hour, minute })
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

/// What the user did to a time picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeInput {
    Hour(u8),
    Minute(u8),
}

/// The chosen time, for applications that keep nothing better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimePickerState {
    pub time: Time,
}

impl TimePickerState {
    pub fn new(time: Time) -> Self {
        Self { time }
    }

    pub fn apply(&mut self, input: TimeInput) {
        match input {
            TimeInput::Hour(hour) => self.time.hour = hour.min(HOURS - 1),
            TimeInput::Minute(minute) => self.time.minute = minute.min(MINUTES - 1),
        }
    }
}

/// Two boards of buttons, the hours and the minutes (every `minute_step`), each a button a finger can hit; the chosen
/// ones are accent colored. Stateless; see [`TimePickerState`].
pub struct TimePicker<'a> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    time: Time,
    minute_step: u8,
    max_width: f32,
    disabled: bool,
}

pub fn time_picker(cx: &ViewCx, key: impl Into<String>, name: impl Into<String>, time: Time) -> TimePicker<'_> {
    TimePicker {
        cx,
        key: key.into(),
        name: name.into(),
        time,
        minute_step: DEFAULT_MINUTE_STEP,
        max_width: f32::INFINITY,
        disabled: false,
    }
}

impl TimePicker<'_> {
    /// The distance between the minutes offered (1 to 30); a minute that is not on the grid, like 7 with a step of 5,
    /// is offered as well while it is chosen.
    #[must_use]
    pub fn minute_step(mut self, step: u8) -> Self {
        self.minute_step = step.clamp(1, MINUTES / 2);
        self
    }

    /// The most it may be wide, as on a phone: the hours and the minutes stand in more rows then. Without it a row holds
    /// eight hours, which takes close to 400 units.
    #[must_use]
    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = width;
        self
    }

    /// The first of `columns` that fits, or the last.
    fn columns(&self, columns: &[usize]) -> usize {
        let gap = self.cx.space(Space::Xs);
        let room = self.max_width - 2.0 * self.cx.space(Space::Sm);
        let cell = self.cx.beside_text(CELL_WIDTH);
        let fits = |count: &&usize| **count as f32 * (cell + gap) - gap <= room;
        columns.iter().find(fits).or(columns.last()).map_or(1, |count| *count)
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn build<Msg: Clone + 'static>(
        self,
        on_input: impl Fn(TimeInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TimeInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let hours: Vec<u8> = (0..HOURS).collect();
        let mut minutes: Vec<u8> = (0..MINUTES).step_by(usize::from(self.minute_step)).collect();
        if !minutes.contains(&self.time.minute) {
            minutes.push(self.time.minute);
            minutes.sort_unstable();
        }
        let hour_board = self.board(
            "hour",
            &hours,
            self.time.hour,
            self.columns(&HOUR_COLUMNS),
            &on_input,
            TimeInput::Hour,
        );
        let minute_board = self.board(
            "minute",
            &minutes,
            self.time.minute,
            self.columns(&MINUTE_COLUMNS),
            &on_input,
            TimeInput::Minute,
        );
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
            .child(Element::text(
                NodeKey::joined(&self.key, "-title"),
                self.time.to_string(),
            ))
            .child(hour_board)
            .child(minute_board)
    }

    fn board<Msg: Clone + 'static>(
        &self,
        part: &str,
        values: &[u8],
        chosen: u8,
        columns: usize,
        on_input: &Arc<dyn Fn(TimeInput) -> Msg + Send + Sync>,
        input: fn(u8) -> TimeInput,
    ) -> Element<Msg> {
        let cells = values.iter().enumerate().map(|(index, &value)| {
            let kind = if value == chosen {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            button(
                self.cx,
                NodeKey::formatted(format_args!("{}-{part}-{value}", self.key)).as_str(),
                format!("{value:02}"),
            )
            .kind(kind)
            .disabled(self.disabled)
            .on_press(on_input(input(value)))
            .map_node(|mut node| {
                node.layout.grid = grid_cell(self.cx, index, columns).into();
                node
            })
        });
        Element::new(NodeKey::formatted(format_args!("{}-{part}s", self.key)), Role::Group)
            .named(format!("{} {part}", self.name))
            .layout(LayoutStyle {
                display: Display::Grid,
                grid: Grid {
                    columns: vec![Track::Px(self.cx.beside_text(CELL_WIDTH)); columns],
                    auto_rows: vec![Track::Auto],
                    ..Grid::default()
                }
                .into(),
                gap: self.cx.space(Space::Xs),
                ..LayoutStyle::default()
            })
            .with_children(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_real_and_print_with_two_digits() {
        assert_eq!(Time::new(24, 0), None);
        assert_eq!(Time::new(7, 60), None);
        assert_eq!(Time::new(7, 5).map(|time| time.to_string()), Some("07:05".to_owned()));
    }

    #[test]
    fn a_row_holds_what_fits_the_width_given() {
        let cx = ViewCx::default();
        let columns = |width| {
            let picker = time_picker(&cx, "time", "Time", Time::default()).max_width(width);
            (picker.columns(&HOUR_COLUMNS), picker.columns(&MINUTE_COLUMNS))
        };
        let gap = cx.space(Space::Xs);
        let board = |count: f32| count * CELL_WIDTH + (count - 1.0) * gap + 2.0 * cx.space(Space::Sm);
        assert_eq!(columns(f32::INFINITY), (8, 6));
        assert_eq!((columns(board(8.0)), columns(board(8.0) - 1.0)), ((8, 6), (6, 6)));
        assert_eq!((columns(board(6.0) - 1.0), columns(10.0)), ((4, 4), (2, 2)));
    }

    #[test]
    fn the_state_takes_the_hour_and_the_minute_apart() {
        let mut state = TimePickerState::new(Time::new(8, 30).expect("a time"));
        state.apply(TimeInput::Hour(17));
        state.apply(TimeInput::Minute(45));
        assert_eq!(state.time, Time { hour: 17, minute: 45 });
        state.apply(TimeInput::Hour(99));
        assert_eq!(state.time.hour, 23);
    }
}
