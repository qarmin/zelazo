//! The date picker through the harness: the month grid, picking by pointer and keys, the month arrows.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_test::{Harness, HarnessError, Selector};
use zelazo_widgets::{Date, DateInput, DatePickerState, date_picker};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("a real day")
}

struct Booking {
    state: DatePickerState,
    booked: Option<Date>,
    disabled: bool,
}

impl App for Booking {
    type Msg = DateInput;

    fn update(&mut self, input: DateInput) -> Task<DateInput> {
        if let Some(day) = self.state.apply(input) {
            self.booked = Some(day);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DateInput> {
        date_picker(cx, "when", "Date", self.state.shown)
            .selected(self.state.selected)
            .today(date(2026, 11, 13))
            .disabled(self.disabled)
            .build(|input| input)
    }
}

fn harness() -> Harness<Booking> {
    harness_disabled(false)
}

fn harness_disabled(disabled: bool) -> Harness<Booking> {
    Harness::new(Booking {
        state: DatePickerState::new(date(2026, 11, 13)),
        booked: None,
        disabled,
    })
    .size(300, 320)
}

/// The color near the corner of a day cell, away from its number.
fn fill(h: &mut Harness<Booking>, day: &str) -> [u8; 4] {
    let rect = h.rect(day).expect("the day");
    let frame = h.frame().expect("a frame");
    frame
        .pixel((rect.x + 4.0) as u32, (rect.y + 4.0) as u32)
        .expect("a pixel in the window")
}

#[test]
fn the_month_starts_on_its_weekday_and_a_press_picks_the_day_under_it() {
    let mut h = harness();
    assert_eq!(h.text("when-title").as_deref(), Some("November 2026"));
    let monday = h.rect("when-weekday-0").unwrap();
    let first = h.rect("when-day-1").unwrap();
    // 2026-11-01 is a Sunday: the last column.
    assert_eq!(first.x, monday.x + 6.0 * 34.0);
    let thirteenth = h.rect("when-day-13").unwrap();
    h.click(Selector::Point(thirteenth.x + 5.0, thirteenth.y + 5.0))
        .unwrap();
    assert_eq!(h.app().state.selected, Some(date(2026, 11, 13)));
    let tree = h.tree().unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.key.as_str() == "when-day-13" && n.state.selected)
    );
    h.assert_clean();
}

#[test]
fn a_press_on_a_place_without_a_day_picks_and_books_nothing() {
    let mut h = harness();
    let monday = h.rect("when-day-2").unwrap();
    let before_the_first = Selector::Point(monday.x + 5.0, monday.y - 20.0);
    h.click_times(before_the_first.clone(), 2).unwrap();
    assert_eq!((h.app().state.selected, h.app().booked), (None, None));
    h.send(DateInput::Pick(date(2026, 10, 6)));
    h.click("when-next").unwrap();
    h.click_times(before_the_first, 2).unwrap();
    assert_eq!(h.text("when-title").as_deref(), Some("November 2026"), "it stays there");
    assert_eq!(h.app().booked, None);
    h.assert_clean();
}

#[test]
fn a_month_that_does_not_exist_is_shown_without_a_name() {
    let shown = Date {
        month: 0,
        ..date(2026, 1, 1)
    };
    let mut h = harness();
    h.send(DateInput::ShowMonth(shown));
    assert_eq!(h.text("when-title").as_deref(), Some(" 2026"));
    h.frame().unwrap();
}

#[test]
fn keys_walk_the_days_into_the_next_month_and_enter_books() {
    let mut h = harness();
    let day = h.rect("when-day-28").unwrap();
    h.click(Selector::Point(day.x + 5.0, day.y + 5.0)).unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2026, 12, 5)));
    assert_eq!(h.text("when-title").as_deref(), Some("December 2026"));
    h.press_key(Key::PageDown, Modifiers::NONE).unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected, Some(date(2027, 1, 31)));
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().booked, Some(date(2027, 1, 31)));
}

#[test]
fn the_arrows_change_the_month_and_keep_the_selection() {
    let mut h = harness();
    h.send(DateInput::Pick(date(2026, 11, 2)));
    h.click("when-next").unwrap();
    assert_eq!(h.text("when-title").as_deref(), Some("December 2026"));
    h.click("when-previous").unwrap();
    h.click("when-previous").unwrap();
    assert_eq!(h.text("when-title").as_deref(), Some("October 2026"));
    assert_eq!(h.app().state.selected, Some(date(2026, 11, 2)));
    h.assert_clean();
}

#[test]
fn the_day_under_the_pointer_is_hovered_and_pressed() {
    let mut h = harness();
    let rest = fill(&mut h, "when-day-10");
    assert_eq!(rest, fill(&mut h, "when-day-11"));
    let tenth = h.rect("when-day-10").unwrap();
    let at = Selector::Point(tenth.x + 16.0, tenth.y + 16.0);
    h.hover(at).unwrap();
    let hovered = fill(&mut h, "when-day-10");
    assert_ne!(hovered, rest, "the day under the pointer");
    assert_eq!(fill(&mut h, "when-day-11"), rest, "the other days stay");
    h.pointer_leave();
    assert_eq!(
        fill(&mut h, "when-day-10"),
        rest,
        "back at rest once the pointer leaves"
    );
    let eleventh = h.rect("when-day-11").unwrap();
    let at = Selector::Point(eleventh.x + 16.0, eleventh.y + 16.0);
    h.hover(at.clone()).unwrap();
    let hovered = fill(&mut h, "when-day-11");
    h.press_down(at).unwrap();
    assert_ne!(fill(&mut h, "when-day-11"), hovered, "pressed differs from hovered");
    h.assert_clean();
}

#[test]
fn a_disabled_picker_hears_neither_the_pointer_nor_the_keys() {
    let mut h = harness_disabled(true);
    let tenth = h.rect("when-day-10").unwrap();
    let at = Selector::Point(tenth.x + 16.0, tenth.y + 16.0);
    let rest = fill(&mut h, "when-day-10");
    h.hover(at.clone()).unwrap();
    assert_eq!(fill(&mut h, "when-day-10"), rest, "no hover on a disabled day");
    for target in [at, Selector::from("when-next")] {
        let clicked = h.click(target);
        assert!(
            matches!(clicked, Ok(None) | Err(HarnessError::Dispatch(_))),
            "{clicked:?}"
        );
    }
    drop(h.focus("when-days"));
    drop(h.press_key(Key::Down, Modifiers::NONE));
    assert_eq!(h.app().state.selected, None);
    assert_eq!(h.text("when-title").as_deref(), Some("November 2026"));
    let tree = h.tree().unwrap();
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.key.as_str() == "when-days" && n.state.disabled)
    );
}
