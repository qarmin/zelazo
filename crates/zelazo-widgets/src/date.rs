use std::fmt;

/// A day of the proleptic Gregorian calendar, for the date picker; no time, no zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    /// 1 to the length of the month.
    pub day: u8,
}

pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Monday first, as ISO 8601 and most of Europe have it.
pub const WEEKDAY_NAMES: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Weekday {
    #[default]
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// How many days it comes after `first` in a week that begins there.
    pub fn after(self, first: Self) -> u8 {
        (self as u8 + 7 - first as u8) % 7
    }
}

/// Steps by days and months end here, so that they never leave what `Date::year` holds.
const FIRST_YEAR: i64 = i32::MIN as i64;
const LAST_YEAR: i64 = i32::MAX as i64;
const FIRST_DAYS: i64 = Date {
    year: i32::MIN,
    month: 1,
    day: 1,
}
.days();
const LAST_DAYS: i64 = Date {
    year: i32::MAX,
    month: 12,
    day: 31,
}
.days();

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// `None` for a day that does not exist (February 30th).
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        ((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)).then_some(Self {
            year,
            month,
            day,
        })
    }

    /// Days since 1970-01-01 (days-from-civil).
    pub const fn days(self) -> i64 {
        let year = self.year as i64 - (self.month <= 2) as i64;
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month = self.month as i64;
        let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + self.day as i64 - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The day `days` after 1970-01-01 (civil-from-days).
    pub fn from_days(days: i64) -> Self {
        let z = days.clamp(FIRST_DAYS, LAST_DAYS) + 719_468;
        let era = z.div_euclid(146_097);
        let day_of_era = z.rem_euclid(146_097);
        let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u8;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        } as u8;
        let year = (year_of_era + era * 400 + i64::from(month <= 2)) as i32;
        Self { year, month, day }
    }

    pub fn add_days(self, days: i64) -> Self {
        Self::from_days(self.days().saturating_add(days))
    }

    /// The same day `months` later, moved back to the month's last day when it has fewer (January 31st + 1 month is
    /// February 28th or 29th).
    pub fn add_months(self, months: i32) -> Self {
        let index = i64::from(self.year) * 12 + i64::from(self.month) - 1 + i64::from(months);
        let index = index.clamp(FIRST_YEAR * 12, LAST_YEAR * 12 + 11);
        let (year, month) = (index.div_euclid(12) as i32, (index.rem_euclid(12) + 1) as u8);
        Self {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
        }
    }

    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday.
        let after_monday = (self.days() + 3).rem_euclid(7) as usize;
        Weekday::ALL.get(after_monday).copied().unwrap_or_default()
    }

    /// The number of its week by ISO 8601: weeks begin on Monday and belong to the year of their Thursday, so the first days of
    /// January may be in week 52 or 53 and the last of December in week 1.
    pub fn iso_week(self) -> u8 {
        let days = self.days();
        let thursday = Self::from_days(days - (days + 3).rem_euclid(7) + 3);
        let new_year = Self {
            month: 1,
            day: 1,
            ..thursday
        };
        ((thursday.days() - new_year.days()) / 7 + 1) as u8
    }

    pub fn first_of_month(self) -> Self {
        Self { day: 1, ..self }
    }

    /// The date of today in UTC, from the system clock.
    pub fn today_utc() -> Self {
        let seconds = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        Self::from_days((seconds / 86_400) as i64)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("a real day")
    }

    #[test]
    fn days_round_trip_across_eras_and_leap_years() {
        for days in [-1_000_000, -719_468, -1, 0, 1, 59, 11_016, 20_000, 2_000_000] {
            assert_eq!(Date::from_days(days).days(), days);
        }
        assert_eq!(date(1970, 1, 1).days(), 0);
        assert_eq!(
            date(2000, 3, 1).days() - date(2000, 2, 28).days(),
            2,
            "2000 is a leap year"
        );
        assert_eq!(date(1900, 3, 1).days() - date(1900, 2, 28).days(), 1, "1900 is not");
        assert!(Date::new(2023, 2, 29).is_none() && Date::new(2024, 2, 29).is_some());
    }

    #[test]
    fn weekdays_and_month_steps_agree_with_the_calendar() {
        assert_eq!(date(2026, 11, 13).weekday(), Weekday::Friday);
        assert_eq!(date(1970, 1, 1).weekday(), Weekday::Thursday);
        assert_eq!(date(2024, 1, 31).add_months(1), date(2024, 2, 29));
        assert_eq!(date(2024, 12, 15).add_months(1), date(2025, 1, 15));
        assert_eq!(date(2024, 1, 15).add_months(-13), date(2022, 12, 15));
        assert_eq!(date(2026, 12, 31).add_days(1), date(2027, 1, 1));
        assert_eq!(date(2026, 11, 13).to_string(), "2026-11-13");
    }

    #[test]
    fn weeks_belong_to_the_year_of_their_thursday() {
        let weeks = [
            ((2026, 12, 25), 52),
            ((2026, 12, 31), 53),
            ((2027, 1, 3), 53),
            ((2027, 1, 4), 1),
            ((2024, 12, 30), 1),
            ((2023, 1, 1), 52),
            ((2021, 1, 1), 53),
        ];
        for ((year, month, day), week) in weeks {
            assert_eq!(date(year, month, day).iso_week(), week, "{year}-{month}-{day}");
        }
        assert!(
            (1..=53).contains(&date(i32::MAX, 12, 31).iso_week()),
            "its Thursday is out of reach"
        );
    }

    #[test]
    fn steps_past_the_last_year_stay_on_its_last_day() {
        let (first, last) = (date(i32::MIN, 1, 1), date(i32::MAX, 12, 31));
        assert_eq!((last.add_days(1), last.add_days(i64::MAX)), (last, last));
        assert_eq!((first.add_days(-1), first.add_days(i64::MIN)), (first, first));
        assert_eq!((last.add_months(1), first.add_months(-1)), (last, first));
        assert_eq!(last.add_months(i32::MIN).add_months(i32::MAX), date(i32::MAX, 11, 30));
    }
}
