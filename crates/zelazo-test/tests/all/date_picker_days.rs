//! The days a date picker lets the user pick, what is noted on them, the days of the months around, the weeks' numbers.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{Date, DateInput, DatePickerState, Weekday, date_picker};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a real day")
}

/// A holiday from 2026-11-10 to 2027-01-05 without weekends.
struct Holiday {
    state: DatePickerState,
    booked: Option<Date>,
    direction: WritingDirection,
}

impl App for Holiday {
    type Msg = DateInput;

    fn update(&mut self, input: DateInput) -> Task<DateInput> {
        if let Some(day) = self.state.apply(input) {
            self.booked = Some(day);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DateInput> {
        cx.directed(self.direction, |cx| {
            date_picker(cx, "when", "Date", self.state.shown)
                .selected(self.state.selected)
                .today(date(2026, 11, 13))
                .range(date(2026, 11, 10)..=date(2027, 1, 5))
                .available(|day| !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday))
                .notes(|day| (day.day == 12).then(|| "2 meetings".to_owned()))
                .week_numbers()
                .days_around()
                .year_arrows()
                .build(|input| input)
        })
    }
}

fn harness() -> Harness<Holiday> {
    harness_directed(WritingDirection::Ltr)
}

fn harness_directed(direction: WritingDirection) -> Harness<Holiday> {
    Harness::new(Holiday {
        state: DatePickerState::new(date(2026, 11, 13)),
        booked: None,
        direction,
    })
    .size(340, 340)
}

fn on(h: &mut Harness<Holiday>, key: &str) -> Selector {
    let rect = h.rect(key).expect("a day");
    Selector::Point(rect.x + 5.0, rect.y + 5.0)
}

fn press(h: &mut Harness<Holiday>, key: &str, times: u8) {
    let at = on(h, key);
    h.click_times(at, times).expect("the days hear a press");
}

#[test]
fn a_press_picks_only_a_day_that_is_allowed() {
    let mut h = harness();
    for refused in ["when-day-9", "when-day-14"] {
        press(&mut h, refused, 2);
        assert_eq!((h.app().state.selected, h.app().booked), (None, None), "{refused}");
    }
    let tree = h.tree().unwrap();
    let disabled = |key: &str| tree.nodes.iter().any(|n| n.key.as_str() == key && n.state.disabled);
    assert!(disabled("when-day-9") && disabled("when-day-14") && !disabled("when-day-10"));
    press(&mut h, "when-day-10", 2);
    assert_eq!(h.app().booked, Some(date(2026, 11, 10)));
    h.assert_clean();
}

#[test]
fn keys_pass_over_what_is_refused_and_stop_at_the_ends() {
    let mut h = harness();
    press(&mut h, "when-day-13", 1);
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2026, 11, 16)), "over the weekend");
    h.press_key(Key::PageUp, Modifiers::NONE).unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2026, 11, 10)));
    h.press_key(Key::PageDown, Modifiers::SHIFT).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2027, 1, 5)));
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2027, 1, 5)));
}

#[test]
fn the_arrows_reach_the_months_of_the_range_only() {
    let mut h = harness();
    let disabled = |h: &mut Harness<Holiday>, key: &str| {
        let tree = h.tree().expect("a tree");
        tree.nodes.iter().any(|n| n.key.as_str() == key && n.state.disabled)
    };
    assert!(disabled(&mut h, "when-previous") && disabled(&mut h, "when-previous-year"));
    h.click("when-next-year").unwrap();
    assert_eq!(h.text("when-title").as_deref(), Some("January 2027"));
    assert!(disabled(&mut h, "when-next") && disabled(&mut h, "when-next-year") && !disabled(&mut h, "when-previous"));
}

#[test]
fn a_day_of_another_month_brings_it_and_a_double_press_books_it() {
    let mut h = harness();
    let height = h.rect("when").unwrap().height;
    // Where December 1st stands in November, December has January 5th, which can be picked too.
    assert_eq!(h.text("when-label-around-36").as_deref(), Some("1"));
    press(&mut h, "when-day-around-36", 2);
    assert_eq!(h.text("when-title").as_deref(), Some("December 2026"));
    assert_eq!(h.app().booked, Some(date(2026, 12, 1)));
    h.send(DateInput::ShowMonth(date(2027, 2, 1)));
    assert_eq!(h.rect("when").unwrap().height, height, "a month of four weeks");
    h.assert_clean();
}

#[test]
fn a_noted_day_has_a_dot_and_tells_the_note() {
    let mut h = harness();
    let (cell, dot) = (h.rect("when-day-12").unwrap(), h.rect("when-dot-12").unwrap());
    assert_eq!(dot.x + dot.width / 2.0, cell.x + cell.width / 2.0);
    assert!(dot.y > cell.y + cell.height / 2.0 && dot.y + dot.height < cell.y + cell.height);
    h.rect("when-dot-13").unwrap_err();
    let tree = h.tree().unwrap();
    let day = tree.nodes.iter().find(|n| n.key.as_str() == "when-day-12").unwrap();
    assert_eq!(day.name.as_deref(), Some("2026-11-12, 2 meetings"));
}

#[test]
fn week_numbers_stand_beside_their_weeks_in_both_directions() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = harness_directed(direction);
        for (week, number, day) in [
            (0, "44", "when-day-1"),
            (2, "46", "when-day-13"),
            (5, "49", "when-day-around-36"),
        ] {
            assert_eq!(
                h.text(format!("when-number-{week}-text").as_str()).as_deref(),
                Some(number)
            );
            let beside = h.rect(format!("when-number-{week}").as_str()).unwrap();
            assert_eq!((beside.y, beside.height), {
                let day = h.rect(day).unwrap();
                (day.y, day.height)
            });
        }
        let (numbers, days) = (h.rect("when-numbers").unwrap(), h.rect("when-days").unwrap());
        assert_eq!(numbers.x < days.x, direction == WritingDirection::Ltr);
        let (header, body) = (h.rect("when-header").unwrap(), h.rect("when-body").unwrap());
        assert_eq!((header.x, header.width), (body.x, body.width));
        h.assert_clean();
    }
}
