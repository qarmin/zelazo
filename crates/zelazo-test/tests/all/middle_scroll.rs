//! A press of the middle button over what scrolls makes it follow the pointer, where the application turned that on.

use zelazo_app::{App, Element, Key, Modifiers, PointerButton, ScrollOffset, Task, ViewCx};
use zelazo_ir::{Cursor, Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{ElementExt, text_area};

const MIDDLE: PointerButton = PointerButton::Middle;
const MARK: (f32, f32) = (100.0, 100.0);

#[derive(Clone, Debug)]
enum Msg {
    Row(usize),
    Middle,
    Note(String),
    /// The list has this many rows, or the note is shown.
    Rows(usize),
    ShowNote,
}

#[derive(Default)]
struct Page {
    rows: usize,
    wide: bool,
    /// The rows take the middle button for themselves.
    takes: bool,
    pressed: Vec<usize>,
    middles: usize,
    note: Option<String>,
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Row(row) => self.pressed.push(row),
            Msg::Middle => self.middles += 1,
            Msg::Rows(rows) => self.rows = rows,
            Msg::ShowNote => self.note = Some(String::new()),
            Msg::Note(note) => self.note = Some(note),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if let Some(note) = &self.note {
            return text_area(cx, "note", "Note", note.clone())
                .build()
                .on_input(Msg::Note)
                .map_node(|mut node| {
                    node.layout.size = sized(200.0, 100.0).size;
                    node
                });
        }
        let width = if self.wide { 900.0 } else { 180.0 };
        let rows = (0..self.rows).map(|row| {
            let plain = Element::container(format!("row-{row}"))
                .layout(sized(width, 20.0))
                .on_press(Msg::Row(row));
            if self.takes {
                plain.on_middle_press(|_| Msg::Middle)
            } else {
                plain
            }
        });
        Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                overflow_x: if self.wide { Overflow::Scroll } else { Overflow::Visible },
                ..sized(200.0, 200.0)
            })
            .with_children(rows)
    }
}

fn harness(page: Page) -> Harness<Page> {
    let mut h = Harness::new(page).size(300, 400);
    h.set_middle_scrolls(true);
    h
}

fn long() -> Page {
    Page {
        rows: 500,
        ..Page::default()
    }
}

fn press(h: &mut Harness<Page>) {
    h.button_down(MARK, MIDDLE, Modifiers::NONE).expect("a press");
}

fn lift(h: &mut Harness<Page>, at: (f32, f32)) {
    h.button_up(at, MIDDLE).expect("a release");
}

fn offset(h: &Harness<Page>, key: &str) -> ScrollOffset {
    h.runtime().ui().scroll.get(&key.into()).copied().unwrap_or_default()
}

fn y(h: &Harness<Page>) -> f64 {
    offset(h, "list").y
}

#[test]
fn a_click_scrolls_towards_the_pointer_until_the_next_press_which_presses_nothing() {
    let mut h = harness(long());
    press(&mut h);
    lift(&mut h, MARK);
    h.advance(500);
    assert_eq!(y(&h), 0.0, "the pointer rests at the mark");
    assert_eq!(h.next_animation_ms(), None, "and nothing asks for frames");
    h.hover((100.0, 200.0)).expect("a move");
    h.advance(1000);
    // 201 units a second at 100 units from the mark.
    assert!((190.0..210.0).contains(&y(&h)), "{}", y(&h));
    assert_eq!(h.cursor(), Cursor::Move);
    h.hover((100.0, 50.0)).expect("a move");
    let before = y(&h);
    h.advance(1000);
    assert!((before - 50.0..before - 30.0).contains(&y(&h)), "{before} -> {}", y(&h));
    h.click((100.0, 50.0)).expect("a click");
    let stopped = y(&h);
    h.hover((100.0, 190.0)).expect("a move");
    h.advance(1000);
    assert_eq!((y(&h), h.app().pressed.len()), (stopped, 0));
    h.click((100.0, 50.0)).expect("a click");
    assert_eq!(h.app().pressed.len(), 1, "the next press is an ordinary one");
    h.assert_clean();
}

#[test]
fn a_button_held_scrolls_until_it_is_let_go() {
    let mut h = harness(long());
    press(&mut h);
    h.hover((100.0, 300.0)).expect("a move below the list");
    h.advance(300);
    h.pointer_leave();
    h.advance(200);
    let far = y(&h);
    assert!((420.0..470.0).contains(&far), "{far}");
    lift(&mut h, (100.0, 300.0));
    h.advance(500);
    assert_eq!((y(&h), h.middle_scrolling()), (far, None));
    h.assert_clean();
}

#[test]
fn the_wheel_keys_and_a_pointer_that_leaves_stop_it() {
    let stops: [(&str, fn(&mut Harness<Page>)); 5] = [
        ("wheel", |h| drop(h.scroll_at(100.0, 180.0, 0.0, 0.0))),
        ("escape", |h| drop(h.key(Key::Escape))),
        ("letter", |h| drop(h.key(Key::Char('x')))),
        ("away", |h| h.pointer_leave()),
        ("keyboard gone", |h| h.release_keys().expect("no keys")),
    ];
    for (name, stop) in stops {
        let mut h = harness(long());
        h.middle_click(MARK).expect("a click");
        h.hover((100.0, 180.0)).expect("a move");
        h.advance(200);
        assert!(h.middle_scrolling().is_some(), "{name}");
        stop(&mut h);
        let stopped = y(&h);
        h.advance(500);
        assert_eq!((y(&h), h.middle_scrolling()), (stopped, None), "{name}");
        h.assert_clean();
    }
}

#[test]
fn a_wide_list_scrolls_both_ways_at_once() {
    let mut h = harness(Page { wide: true, ..long() });
    h.middle_click(MARK).expect("a click");
    h.hover((180.0, 180.0)).expect("a move");
    h.advance(500);
    let at = offset(&h, "list");
    assert!(at.x > 50.0 && (at.x - at.y).abs() < 1.0, "{at:?}");
    h.assert_clean();
}

#[test]
fn at_its_end_a_list_asks_for_no_frames_and_goes_on_when_it_grows() {
    let mut h = harness(Page {
        rows: 12,
        ..Page::default()
    });
    h.middle_click(MARK).expect("a click");
    h.hover((100.0, 200.0)).expect("a move");
    h.advance(1000);
    assert_eq!((y(&h), h.next_animation_ms()), (40.0, None));
    h.send(Msg::Rows(100));
    h.advance(500);
    assert!(y(&h) > 100.0, "{}", y(&h));
    h.assert_clean();
}

#[test]
fn a_list_that_goes_away_takes_the_mark_with_it() {
    let mut h = harness(long());
    h.middle_click(MARK).expect("a click");
    h.hover((100.0, 180.0)).expect("a move");
    h.advance(100);
    h.send(Msg::ShowNote);
    h.advance(100);
    assert_eq!(h.middle_scrolling(), None);
    h.assert_clean();
}

#[test]
fn it_starts_nowhere_without_the_setting_or_where_nothing_scrolls_or_the_button_is_taken() {
    let starts_nothing = |page: Page, on: bool, middles: usize| {
        let mut h = harness(page);
        h.set_middle_scrolls(on);
        h.middle_click((50.0, 30.0)).expect("a click");
        assert_eq!((h.middle_scrolling(), h.app().middles), (None, middles));
    };
    starts_nothing(long(), false, 0);
    let few = Page {
        rows: 3,
        ..Page::default()
    };
    starts_nothing(few, true, 0);
    starts_nothing(Page { takes: true, ..long() }, true, 1);
}

#[test]
fn a_text_takes_what_is_selected_elsewhere_and_scrolls_when_nothing_is() {
    let lines: Vec<String> = (0..50).map(|line| format!("line {line}")).collect();
    let mut h = harness(Page {
        note: Some(lines.join("\n")),
        ..Page::default()
    });
    let note = Selector::Point(60.0, 50.0);
    h.middle_click(note.clone()).expect("a click");
    assert!(h.middle_scrolling().is_some());
    h.key(Key::Escape).expect("a key");
    h.set_primary_selection("pasted");
    h.middle_click(note).expect("a click");
    assert_eq!(h.middle_scrolling(), None);
    assert!(h.app().note.as_ref().is_some_and(|note| note.contains("pasted")));
}

#[test]
fn the_mark_shows_the_ways_the_box_scrolls() {
    for (wide, polygons) in [(false, 2), (true, 4)] {
        let mut h = harness(Page { wide, ..long() });
        h.middle_click(MARK).expect("a click");
        let (list, _) = h.display_list().expect("a list");
        let mark = list
            .commands
            .iter()
            .filter(|command| command.key.as_str() == "zelazo-middle-scroll");
        let arrows = mark.filter(|command| matches!(command.op, zelazo_scene::Op::Polygon { .. }));
        assert_eq!(arrows.count(), polygons);
        h.assert_clean();
    }
}
