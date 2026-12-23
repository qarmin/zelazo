//! Tracks and calendars where the text runs from the right: they begin there, for the eye, the pointer and the arrows.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_widgets::{
    Date, DateInput, DatePickerState, RangeInput, RangeState, Time, column, date_picker, range_slider, time_picker,
};

struct Pickers {
    range: RangeState,
    date: DatePickerState,
}

#[derive(Clone, Debug)]
enum Msg {
    Range(RangeInput),
    Date(DateInput),
    Time,
}

impl App for Pickers {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Range(input) => drop(self.range.apply(input)),
            Msg::Date(input) => drop(self.date.apply(input)),
            Msg::Time => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(WritingDirection::Rtl, |cx| {
            let range = range_slider(cx, "range", "Range", &self.range, 0.0..=100.0).width(216.0);
            let date = date_picker(cx, "date", "Date", self.date.shown).selected(self.date.selected);
            let time = time_picker(cx, "time", "Time", Time::default());
            let parts = [
                range.build(Msg::Range),
                date.build(Msg::Date),
                time.build(|_| Msg::Time),
            ];
            column(cx, "page", Space::Md, parts)
        })
    }
}

/// 1 November 2026 is a Sunday, the last day of its week.
fn pickers() -> Harness<Pickers> {
    let shown = Date::new(2026, 11, 1).expect("a real day");
    let app = Pickers {
        range: RangeState::new(20.0, 60.0),
        date: DatePickerState::new(shown),
    };
    Harness::new(app).size(500, 700)
}

#[test]
fn a_range_runs_from_the_right() {
    let mut h = pickers();
    let track = h.rect("range").unwrap();
    let from_right = |x: f32| track.right() - x;
    assert_eq!(from_right(h.rect("range-low").unwrap().center().x), 48.0);
    assert_eq!(from_right(h.rect("range-high").unwrap().center().x), 128.0);
    let fill = h.rect("range-fill").unwrap();
    assert_eq!((from_right(fill.right()), from_right(fill.x)), (48.0, 128.0));

    h.click((track.right() - 28.0, track.center().y)).unwrap();
    assert_eq!((h.app().range.low, h.app().range.high), (10.0, 60.0));
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().range.low, 11.0, "Left goes on along the track");
    h.key(Key::Right).unwrap();
    h.key(Key::Right).unwrap();
    h.key(Key::Up).unwrap();
    assert_eq!(h.app().range.low, 10.0);
    h.assert_clean();
}

#[test]
fn a_week_begins_at_the_right_and_a_press_finds_the_day_under_it() {
    let mut h = pickers();
    let (first, last) = (h.rect("date-weekday-0").unwrap(), h.rect("date-weekday-6").unwrap());
    assert!(first.x > last.x);
    assert!(h.rect("date-previous").unwrap().x > h.rect("date-next").unwrap().x);
    for day in 1..=30 {
        let cell = h.rect(format!("date-day-{day}").as_str()).unwrap();
        let weekday = (day + 5) % 7;
        let name = h.rect(format!("date-weekday-{weekday}").as_str()).unwrap();
        assert_eq!(cell.x, name.x, "day {day} under its weekday");
        h.click((cell.center().x, cell.center().y)).unwrap();
        assert_eq!(h.app().date.selected, Date::new(2026, 11, day));
    }
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().date.selected, Date::new(2026, 11, 29));
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().date.selected, Date::new(2026, 11, 30));
    h.assert_clean();
}

#[test]
fn the_hours_are_read_from_the_right() {
    let mut h = pickers();
    let mut at = |hour: u8| h.rect(format!("time-hour-{hour}").as_str()).unwrap();
    let (first, second, below) = (at(0), at(1), at(8));
    assert!(first.x > second.x && below.y > first.y);
    assert_eq!((first.y, first.x), (second.y, below.x));
}
