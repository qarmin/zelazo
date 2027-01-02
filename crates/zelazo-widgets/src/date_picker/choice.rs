//! Which days can be picked and where the keys go among them.

use std::{
    ops::{Bound, RangeBounds},
    sync::Arc,
};

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{Date, days_in_month};

/// How many steps a key looks for a day that can be picked before it stays where it was.
const SEARCHED_STEPS: usize = 366;
const WEEK: i64 = 7;
/// Months in a year.
pub(super) const YEAR: i32 = 12;

/// The day a key moves to from `from`, or `None` for keys the picker leaves alone. Shift with a page key goes by a year.
pub fn date_key(key: Key, modifiers: Modifiers, from: Date) -> Option<Date> {
    if modifiers == Modifiers::SHIFT {
        return match key {
            Key::PageUp => Some(from.add_months(-YEAR)),
            Key::PageDown => Some(from.add_months(YEAR)),
            _ => None,
        };
    }
    if modifiers != Modifiers::NONE {
        return None;
    }
    let last = days_in_month(from.year, from.month);
    Some(match key {
        Key::Left | Key::Right | Key::Up | Key::Down => from.add_days(arrow_stride(key)?),
        Key::PageUp => from.add_months(-1),
        Key::PageDown => from.add_months(1),
        Key::Home => from.first_of_month(),
        Key::End => Date { day: last, ..from },
        _ => return None,
    })
}

/// How many days an arrow goes.
fn arrow_stride(key: Key) -> Option<i64> {
    Some(match key {
        Key::Left => -1,
        Key::Right => 1,
        Key::Up => -WEEK,
        Key::Down => WEEK,
        _ => return None,
    })
}

/// The days that can be picked: between two days, and of those the ones the application lets.
#[derive(Clone, Default)]
pub(super) struct Choice {
    first: Option<Date>,
    last: Option<Date>,
    available: Option<Arc<dyn Fn(Date) -> bool + Send + Sync>>,
}

impl Choice {
    pub(super) fn set_range(&mut self, range: &impl RangeBounds<Date>) {
        self.first = match range.start_bound() {
            Bound::Included(first) => Some(*first),
            Bound::Excluded(before) => Some(before.add_days(1)),
            Bound::Unbounded => None,
        };
        self.last = match range.end_bound() {
            Bound::Included(last) => Some(*last),
            Bound::Excluded(after) => Some(after.add_days(-1)),
            Bound::Unbounded => None,
        };
    }

    pub(super) fn set_available(&mut self, available: impl Fn(Date) -> bool + Send + Sync + 'static) {
        self.available = Some(Arc::new(available));
    }

    pub(super) fn allows(&self, date: Date) -> bool {
        self.holds(date) && self.available.as_ref().is_none_or(|available| available(date))
    }

    fn holds(&self, date: Date) -> bool {
        self.first.is_none_or(|first| first <= date) && self.last.is_none_or(|last| date <= last)
    }

    /// `date`, or the end of the range nearest to it.
    fn within(&self, date: Date) -> Date {
        let date = self.first.map_or(date, |first| date.max(first));
        self.last.map_or(date, |last| date.min(last))
    }

    /// The month `months` after `shown`, or the last one before it that has a day of the range; `None` where the range
    /// has nothing more that way.
    pub(super) fn month(&self, shown: Date, months: i32) -> Option<Date> {
        let to = shown.add_months(months);
        let last = self.last.map(Date::first_of_month);
        let first = self.first.map(Date::first_of_month);
        let to = first.map_or(to, |first| to.max(first));
        let to = last.map_or(to, |last| to.min(last));
        (if months < 0 { to < shown } else { to > shown }).then_some(to)
    }

    fn search(&self, from: Date, stride: i64) -> Option<Date> {
        std::iter::successors(Some(from), |date| Some(date.add_days(stride)))
            .take(SEARCHED_STEPS)
            .take_while(|date| self.holds(*date))
            .find(|date| self.allows(*date))
    }

    fn search_both_ways(&self, from: Date, stride: i64) -> Option<Date> {
        self.search(from, stride).or_else(|| self.search(from, -stride))
    }

    /// The day a key goes to from the selected one, past those that cannot be picked; `from` itself where there is none.
    /// `None` for keys the picker leaves alone.
    pub(super) fn reach(&self, key: Key, modifiers: Modifiers, from: Date) -> Option<Date> {
        let to = date_key(key, modifiers, from)?;
        if !self.holds(from) {
            return Some(self.enter(from));
        }
        let found = match (key, arrow_stride(key)) {
            (_, Some(stride)) => self.search(to, stride),
            (Key::Home, _) => self.search(self.within(to), 1),
            (Key::End, _) => self.search(self.within(to), -1),
            _ => self.search_both_ways(self.within(to), if to < from { -1 } else { 1 }),
        };
        Some(found.unwrap_or(from))
    }

    /// The day the keys come to in a month without a selected one: `entry`, or the nearest after it, else before it.
    fn enter(&self, entry: Date) -> Date {
        self.search_both_ways(self.within(entry), 1).unwrap_or(entry)
    }

    /// The day a key goes to in a month without a selected one: an arrow comes to `entry` instead of going on from there.
    pub(super) fn first_reached(&self, key: Key, modifiers: Modifiers, entry: Date) -> Option<Date> {
        let to = self.reach(key, modifiers, entry)?;
        Some(if arrow_stride(key).is_some() {
            self.enter(entry)
        } else {
            to
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("a real day")
    }

    fn of_november(day: u8) -> Date {
        date(2026, 11, day)
    }

    fn go(choice: &Choice, key: Key, from: Date) -> Date {
        choice.reach(key, Modifiers::NONE, from).expect("a key of the picker")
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
    fn arrows_stop_at_the_ends_of_a_range_and_pages_go_to_them() {
        let mut choice = Choice::default();
        choice.set_range(&(of_november(10)..=of_november(20)));
        assert_eq!(go(&choice, Key::Right, of_november(20)), of_november(20));
        assert_eq!(go(&choice, Key::Up, of_november(12)), of_november(12));
        assert_eq!(go(&choice, Key::Up, of_november(18)), of_november(11));
        assert_eq!(go(&choice, Key::PageDown, of_november(12)), of_november(20));
        assert_eq!(go(&choice, Key::PageUp, of_november(12)), of_november(10));
        assert_eq!(go(&choice, Key::Home, of_november(12)), of_november(10));
        assert_eq!(go(&choice, Key::End, of_november(12)), of_november(20));
        assert_eq!(
            go(&choice, Key::Left, date(2027, 5, 1)),
            of_november(20),
            "from outside"
        );
    }

    #[test]
    fn a_range_may_be_open_or_leave_its_ends_out() {
        let mut choice = Choice::default();
        choice.set_range(&(of_november(10)..));
        assert!(!choice.allows(of_november(9)) && choice.allows(of_november(10)) && choice.allows(date(9999, 1, 1)));
        choice.set_range(&(of_november(10)..of_november(12)));
        assert!(choice.allows(of_november(11)) && !choice.allows(of_november(12)));
    }

    #[test]
    fn an_empty_range_lets_nothing_and_leaves_the_keys_where_they_are() {
        let mut choice = Choice::default();
        choice.set_range(&(of_november(20)..of_november(10)));
        for key in [Key::Left, Key::Down, Key::PageUp, Key::Home, Key::End] {
            let to = go(&choice, key, of_november(15));
            assert_eq!((to, choice.allows(to)), (of_november(15), false), "{key:?}");
        }
        assert_eq!(
            (choice.month(of_november(1), 1), choice.month(of_november(1), -1)),
            (None, None)
        );
    }

    #[test]
    fn keys_pass_over_days_that_are_not_available() {
        let mut choice = Choice::default();
        // 2026-11-14 is a Saturday.
        choice.set_available(|date| (date.days() + 3).rem_euclid(7) < 5);
        assert_eq!(go(&choice, Key::Right, of_november(13)), of_november(16));
        assert_eq!(go(&choice, Key::Left, of_november(16)), of_november(13));
        assert_eq!(go(&choice, Key::Home, of_november(13)), of_november(2));
        assert_eq!(go(&choice, Key::End, date(2026, 10, 13)), date(2026, 10, 30));
        assert_eq!(go(&choice, Key::PageDown, date(2026, 10, 14)), of_november(16));
        assert_eq!(
            choice.first_reached(Key::Down, Modifiers::NONE, of_november(1)),
            Some(of_november(2))
        );
        choice.set_available(|_| false);
        assert_eq!(go(&choice, Key::Right, of_november(13)), of_november(13));
    }

    #[test]
    fn arrows_of_the_month_end_where_the_range_does() {
        let mut choice = Choice::default();
        choice.set_range(&(of_november(10)..=date(2027, 2, 3)));
        let shown = of_november(1);
        assert_eq!(choice.month(shown, -1), None);
        assert_eq!(choice.month(shown, 1), Some(date(2026, 12, 1)));
        assert_eq!(choice.month(shown, YEAR), Some(date(2027, 2, 1)), "a year is too far");
        assert_eq!(choice.month(date(2028, 1, 1), 1), None);
        assert_eq!(choice.month(date(2028, 1, 1), -1), Some(date(2027, 2, 1)));
    }
}
