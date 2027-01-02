//! The days of the month on show: where each is, how it looks, the pointer and the keys on them.

use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space};
use zelazo_behavior::{Date, WEEKDAY_NAMES, Weekday, days_in_month};
use zelazo_ir::{
    Align, Edges, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow, Position, Role, Shown, State, Style, Track,
    WritingDirection,
    tokens::{color, radius, typography},
};

use super::{DAY_GAP, DateInput, DatePicker, OnInput, grid_style, grid_width};
use crate::{
    direction::grid_cell,
    style::{boxed, px, token},
};

/// With the days of the months around it, every month takes as many, so that its height does not change.
const WEEKS_WITH_AROUND: usize = 6;
const WEEK_DAYS: usize = 7;
/// Percent.
const REFUSED_OPACITY: u8 = 50;
const DOT: f32 = 4.0;
const DOT_BOTTOM: f32 = 3.0;

/// The places of a month: seven to a week, counted from the start of the week its first day is in.
#[derive(Clone, Copy)]
pub(super) struct Month {
    first: Date,
    week_start: Weekday,
    /// How many days of its first week come before it.
    offset: usize,
    length: usize,
    /// Whether the days of the months around it are there too.
    around: bool,
}

impl Month {
    pub(super) fn new(first: Date, week_start: Weekday, around: bool) -> Self {
        Self {
            first,
            week_start,
            offset: usize::from(first.weekday().after(week_start)),
            length: usize::from(days_in_month(first.year, first.month)),
            around,
        }
    }

    pub(super) fn weeks(self) -> usize {
        if self.around {
            WEEKS_WITH_AROUND
        } else {
            (self.offset + self.length).div_ceil(WEEK_DAYS)
        }
    }

    /// The day at a place, if there is one.
    fn day(self, place: usize) -> Option<Date> {
        match place.checked_sub(self.offset).filter(|day| *day < self.length) {
            Some(day) => Some(Date {
                day: day as u8 + 1,
                ..self.first
            }),
            None => self.around.then(|| self.at(place)),
        }
    }

    /// The day at a place, also past the ends of the month.
    fn at(self, place: usize) -> Date {
        self.first.add_days(place as i64 - self.offset as i64)
    }

    /// The number of a week by ISO 8601, which has the number of its Thursday.
    pub(super) fn week_number(self, week: usize) -> u8 {
        let thursday = usize::from(Weekday::Thursday.after(self.week_start));
        self.at(week * WEEK_DAYS + thursday).iso_week()
    }

    /// The place under a point of the days, if there is a day.
    fn place_at(self, x: f32, y: f32, day: f32) -> Option<usize> {
        let step = day + DAY_GAP;
        let (column, row) = ((x / step).floor(), (y / step).floor());
        if !(0.0..WEEK_DAYS as f32).contains(&column) || !(0.0..self.weeks() as f32).contains(&row) {
            return None;
        }
        let place = row as usize * WEEK_DAYS + column as usize;
        self.day(place).map(|_| place)
    }

    /// Whether a press on `picked` at this place, in the month before or after, brought this month: the second press of a
    /// double one then lands on another day.
    fn brought_by(self, place: usize, picked: Date) -> bool {
        self.around
            && self.day(place) != Some(picked)
            && [-1, 1].into_iter().any(|months| {
                Self::new(self.first.add_months(months), self.week_start, true).day(place) == Some(picked)
            })
    }
}

impl DatePicker<'_> {
    pub(super) fn month(&self) -> Month {
        Month::new(self.shown, self.week_start, self.days_around)
    }

    pub(super) fn days<Msg: 'static>(&self, on_input: OnInput<Msg>) -> Element<Msg> {
        let month = self.month();
        let days_key = NodeKey::joined(&self.key, "-days");
        let touched = self.touched_place(days_key.as_str(), month);
        let day_cell = self.day_cell();
        let weeks = (0..month.weeks()).map(|week| {
            let places = week * WEEK_DAYS..(week + 1) * WEEK_DAYS;
            let cells = places.filter_map(|place| {
                let touch = touched.filter(|&(touched, _)| touched == place);
                Some(self.cell(place, month.day(place)?, touch.map(|(_, shown)| shown)))
            });
            Element::new(NodeKey::formatted(format_args!("{}-week-{week}", self.key)), Role::Row)
                .layout(grid_style(day_cell, Track::Px(day_cell)))
                .with_children(cells)
        });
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
            days
        } else {
            self.listen(days, month, on_input)
        }
    }

    fn listen<Msg: 'static>(&self, days: Element<Msg>, month: Month, on_input: OnInput<Msg>) -> Element<Msg> {
        let (press_input, key_input) = (Arc::clone(&on_input), on_input);
        let (press_choice, choice) = (self.choice.clone(), self.choice.clone());
        let (shown, selected, today) = (self.shown, self.selected, self.today);
        let (along, direction) = (self.along(), self.cx.direction());
        let day_cell = self.day_cell();
        days.on_pointer_down(move |press| {
            let place = month.place_at(along(press.x), press.y, day_cell);
            let day = place.and_then(|place| month.day(place));
            let twice = press.clicks == 2;
            if let (true, Some(place), Some(brought)) = (twice, place, selected)
                && month.brought_by(place, brought)
            {
                return press_input(DateInput::Activate(brought));
            }
            press_input(match day.filter(|day| press_choice.allows(*day)) {
                Some(date) if twice => DateInput::Activate(date),
                Some(date) => DateInput::Pick(date),
                // A place of the grid without a day that can be picked: nothing changes.
                None => DateInput::ShowMonth(shown),
            })
        })
        .on_key(move |key, modifiers| {
            let on_show = |date: &Date| date.first_of_month() == shown;
            let picked = selected.filter(on_show);
            if matches!(key, Key::Enter | Key::Space) && modifiers == Modifiers::NONE {
                return Some(key_input(DateInput::Activate(
                    picked.filter(|day| choice.allows(*day))?,
                )));
            }
            let to = match picked {
                Some(from) => choice.reach(key.along_text(direction), modifiers, from)?,
                None => choice.first_reached(key, modifiers, today.filter(on_show).unwrap_or(shown))?,
            };
            Some(key_input(if choice.allows(to) {
                DateInput::Pick(to)
            } else {
                DateInput::ShowMonth(shown)
            }))
        })
    }

    fn cell<Msg>(&self, place: usize, date: Date, touch: Option<Shown>) -> Element<Msg> {
        let picked = self.selected == Some(date);
        let allowed = self.choice.allows(date);
        let around = date.first_of_month() != self.shown;
        // Days of the months around may have the number of one of this month.
        let (id, number) = if around {
            ("around-", place)
        } else {
            ("", usize::from(date.day))
        };
        let mut style = boxed(if picked { color::ACCENT } else { color::SURFACE }, None, radius::SM);
        if self.today == Some(date) {
            style.border = Some(token(color::ACCENT));
        }
        if let Some(touch) = touch.filter(|_| allowed) {
            style = style.shown_as(touch);
        }
        if !allowed && !picked {
            style.fill = None;
        }
        let ink = match (picked, around) {
            (true, _) => Some(color::ON_ACCENT),
            (false, true) => Some(color::ON_SURFACE_MUTED),
            (false, false) => None,
        };
        let note = self.notes.as_ref().and_then(|notes| notes(date));
        let name = match &note {
            Some(note) if !note.is_empty() => format!("{date}, {note}"),
            _ => date.to_string(),
        };
        let mut label_style = Style {
            foreground: ink.map(token),
            ..Style::default()
        };
        if !allowed {
            // Muted ink alone is what the days of the months around have.
            label_style.effects.opacity = Some(REFUSED_OPACITY);
        }
        let label = Element::text(
            NodeKey::formatted(format_args!("{}-label-{id}{number}", self.key)),
            date.day.to_string(),
        )
        .style(label_style);
        let dot = note.map(|_| {
            let fill = match (picked, allowed) {
                (true, _) => color::ON_ACCENT,
                (false, true) => color::ACCENT,
                (false, false) => color::ON_SURFACE_MUTED,
            };
            Element::container(NodeKey::formatted(format_args!("{}-dot-{id}{number}", self.key)))
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        bottom: Some(DOT_BOTTOM),
                        left: Some((self.day_cell() - DOT) / 2.0),
                        top: None,
                        right: None,
                    },
                    size: px(DOT, DOT),
                    ..LayoutStyle::default()
                })
                .style(boxed(fill, None, radius::FULL))
        });
        Element::container(NodeKey::formatted(format_args!("{}-day-{id}{number}", self.key)))
            .role(Role::Cell)
            .named(name)
            .state(State {
                selected: picked,
                disabled: !allowed,
                ..State::default()
            })
            .layout(LayoutStyle {
                align_items: Align::Center,
                justify: Justify::Center,
                grid: grid_cell(self.cx, place % WEEK_DAYS, WEEK_DAYS).into(),
                ..LayoutStyle::default()
            })
            .style(style)
            .with_children(std::iter::once(label).chain(dot))
    }

    pub(super) fn weekdays<Msg>(&self) -> Element<Msg> {
        let names = WEEKDAY_NAMES
            .iter()
            .zip(Weekday::ALL)
            .enumerate()
            .map(|(index, (name, day))| {
                let place = usize::from(day.after(self.week_start));
                Element::container(NodeKey::formatted(format_args!("{}-weekday-{index}", self.key)))
                    .layout(LayoutStyle {
                        justify: Justify::Center,
                        grid: grid_cell(self.cx, place, WEEK_DAYS).into(),
                        ..LayoutStyle::default()
                    })
                    .child(
                        Element::text(
                            NodeKey::formatted(format_args!("{}-weekday-{index}-name", self.key)),
                            *name,
                        )
                        .style(muted_ink()),
                    )
            });
        Element::container(NodeKey::joined(&self.key, "-weekdays"))
            .layout(grid_style(self.day_cell(), Track::Auto))
            .with_children(names)
    }

    /// `days` under `weekdays` with the numbers of the weeks beside them.
    pub(super) fn beside_week_numbers<Msg>(&self, weekdays: Element<Msg>, days: Element<Msg>) -> Element<Msg> {
        let month = self.month();
        let numbers = (0..month.weeks()).map(|week| {
            let number = month.week_number(week);
            let key = NodeKey::formatted(format_args!("{}-number-{week}", self.key));
            let text = Element::text(NodeKey::joined(key.as_str(), "-text"), number.to_string()).style(Style {
                typography: Some(token(typography::CAPTION)),
                ..muted_ink()
            });
            Element::new(key, Role::Label)
                .named(format!("Week {number}"))
                .layout(LayoutStyle {
                    align_items: Align::Center,
                    justify: Justify::Center,
                    size: px(self.day_cell(), self.day_cell()),
                    ..LayoutStyle::default()
                })
                .child(text)
        });
        let column = |id: &str, gap: f32| {
            Element::container(NodeKey::joined(&self.key, id)).layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap,
                ..LayoutStyle::default()
            })
        };
        Element::container(NodeKey::joined(&self.key, "-body"))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                align_items: Align::End,
                gap: DAY_GAP,
                ..LayoutStyle::default()
            })
            .child(column("-numbers", DAY_GAP).with_children(numbers))
            .child(column("-columns", self.cx.space(Space::Sm)).with_children([weekdays, days]))
    }

    /// How far a point `x` from the left of the days is from where the week begins.
    fn along(&self) -> impl Fn(f32) -> f32 + Send + Sync + use<> {
        let (direction, width) = (self.cx.direction(), grid_width(self.day_cell()));
        move |x| match direction {
            WritingDirection::Ltr => x,
            WritingDirection::Rtl => width - x,
        }
    }

    /// The place under the pointer and whether a press is down on it; the days do not hear the pointer, their grid does.
    fn touched_place(&self, days_key: &str, month: Month) -> Option<(usize, Shown)> {
        if self.disabled {
            return None;
        }
        let (along, cell) = (self.along(), self.day_cell());
        let place = self
            .cx
            .pointed_part(days_key, move |x, y| month.place_at(along(x), y, cell))?;
        let shown = if self.cx.is_pressed(days_key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((place, shown))
    }
}

fn muted_ink() -> Style {
    Style {
        foreground: Some(token(color::ON_SURFACE_MUTED)),
        ..Style::default()
    }
}
