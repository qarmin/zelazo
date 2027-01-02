use std::sync::OnceLock;

use icu_calendar::{Gregorian, types::Weekday as IcuWeekday, week::WeekInformation};
use icu_datetime::{
    FixedCalendarDateTimeFormatter as Formatter, NoCalendarFormatter,
    fieldsets::{E, M, T, YM, YMD, YMDE},
    input::{Date as IcuDate, Time as IcuTime},
};
use zelazo_behavior::{Date, Time, Weekday};

use super::Locale;

/// How much room a date takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DateLength {
    /// `02.01.2027`, `1/2/27`.
    Short,
    /// `2 sty 2027`, `Jan 2, 2027`.
    #[default]
    Medium,
    /// `2 stycznia 2027`, `January 2, 2027`.
    Long,
    /// `sobota, 2 stycznia 2027`, `Saturday, January 2, 2027`.
    Full,
}

type Made<Fields> = OnceLock<Option<Formatter<Gregorian, Fields>>>;

/// The Gregorian calendar in every language, as the date picker has it, so a date and the picker beside it agree.
#[derive(Default)]
pub(super) struct Dates {
    short: Made<YMD>,
    medium: Made<YMD>,
    long: Made<YMD>,
    full: Made<YMDE>,
    month_and_year: Made<YM>,
    month: Made<M>,
    weekday: Made<E>,
    short_weekday: Made<E>,
    time: OnceLock<Option<NoCalendarFormatter<T>>>,
}

/// Writes `$day` with the formatter in `$made` of `$locale`, made with `$fields` the first time.
macro_rules! written {
    ($locale:expr, $made:ident, $fields:expr, $day:expr) => {{
        let id = &$locale.0.id;
        let made = $locale
            .0
            .dates
            .$made
            .get_or_init(|| Formatter::try_new(id.into(), $fields).ok());
        let day = IcuDate::try_new_gregorian($day.year, $day.month, $day.day).ok();
        made.as_ref().zip(day).map(|(made, day)| made.format(&day).to_string())
    }};
}

impl Locale {
    /// A date as it is written in a text or a table.
    pub fn date(&self, day: Date, length: DateLength) -> String {
        let written = match length {
            DateLength::Short => written!(self, short, YMD::short(), day),
            DateLength::Medium => written!(self, medium, YMD::medium(), day),
            DateLength::Long => written!(self, long, YMD::long(), day),
            DateLength::Full => written!(self, full, YMDE::long(), day),
        };
        // ICU has no years of more than four digits.
        written.unwrap_or_else(|| day.to_string())
    }

    /// The time of day: `15:04`, or `3:04 PM` where the clock has twelve hours.
    pub fn time(&self, time: Time) -> String {
        let id = &self.0.id;
        let made = self
            .0
            .dates
            .time
            .get_or_init(|| NoCalendarFormatter::try_new(id.into(), T::hm()).ok());
        let at = IcuTime::try_new(time.hour, time.minute, 0, 0).ok();
        let written = made.as_ref().zip(at).map(|(made, at)| made.format(&at).to_string());
        written.unwrap_or_else(|| time.to_string())
    }

    /// The month and the year of `day`, as the title of a calendar: `styczeń 2027`.
    pub fn month_and_year(&self, day: Date) -> String {
        written!(self, month_and_year, YM::long(), day).unwrap_or_else(|| day.to_string())
    }

    /// The name of a month by its number, standing alone; empty for a number that is none.
    pub fn month(&self, month: u8) -> String {
        let day = Date::new(SOME_MONDAY.year, month, 1);
        day.and_then(|day| written!(self, month, M::long(), day))
            .unwrap_or_default()
    }

    /// The name of a day of the week; the short one (`sob.`) for the head of a column.
    pub fn weekday(&self, weekday: Weekday, length: DateLength) -> String {
        let day = SOME_MONDAY.add_days(weekday.after(Weekday::Monday).into());
        let written = match length {
            DateLength::Short | DateLength::Medium => written!(self, short_weekday, E::short(), day),
            DateLength::Long | DateLength::Full => written!(self, weekday, E::long(), day),
        };
        written.unwrap_or_default()
    }

    /// The day a week begins with: Monday in Poland, Sunday in the United States, Saturday in Egypt.
    pub fn first_weekday(&self) -> Weekday {
        let week = WeekInformation::try_new((&self.0.id).into());
        week.map_or(Weekday::Monday, |week| match week.first_weekday {
            IcuWeekday::Monday => Weekday::Monday,
            IcuWeekday::Tuesday => Weekday::Tuesday,
            IcuWeekday::Wednesday => Weekday::Wednesday,
            IcuWeekday::Thursday => Weekday::Thursday,
            IcuWeekday::Friday => Weekday::Friday,
            IcuWeekday::Saturday => Weekday::Saturday,
            IcuWeekday::Sunday => Weekday::Sunday,
        })
    }
}

const SOME_MONDAY: Date = Date {
    year: 2027,
    month: 1,
    day: 4,
};
