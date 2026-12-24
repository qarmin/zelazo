//! A box resized by the grip in its corner: by the pointer, by the arrows, in a right-to-left area.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Cursor, Dimension, FlexDirection, LayoutStyle, Size, WritingDirection};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{label, resizable};

const fn size(width: f32, height: f32) -> Size<f32> {
    Size { width, height }
}

struct Note {
    size: Size<f32>,
    direction: WritingDirection,
    height_only: bool,
}

impl App for Note {
    type Msg = Size<f32>;

    fn update(&mut self, msg: Size<f32>) -> Task<Size<f32>> {
        self.size = msg;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Size<f32>> {
        cx.directed(self.direction, |cx| {
            let note =
                resizable(cx, "note", self.size, label("text", "A note")).limits(size(60.0, 40.0), size(500.0, 300.0));
            let note = if self.height_only { note.height_only() } else { note };
            Element::container("page")
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    align_items: match self.direction {
                        WritingDirection::Ltr => zelazo_ir::Align::Start,
                        WritingDirection::Rtl => zelazo_ir::Align::End,
                    },
                    size: Size {
                        width: Dimension::Percent(100.0),
                        height: Dimension::Percent(100.0),
                    },
                    ..LayoutStyle::default()
                })
                .child(note.on_resize(|size| size))
        })
    }
}

fn note(direction: WritingDirection, height_only: bool) -> Harness<Note> {
    Harness::new(Note {
        size: size(200.0, 100.0),
        direction,
        height_only,
    })
    .size(400, 400)
}

fn laid(h: &mut Harness<Note>) -> (f32, f32) {
    let rect = h.rect("note").expect("the box");
    (rect.width, rect.height)
}

fn pull(h: &mut Harness<Note>, dx: f32, dy: f32) {
    let grip = h.rect("note-grip").expect("the grip").center();
    h.drag(
        Selector::Point(grip.x, grip.y),
        Selector::Point(grip.x + dx, grip.y + dy),
    )
    .expect("a drag");
}

#[test]
fn the_grip_in_the_corner_resizes_the_box_within_its_limits() {
    let mut h = note(WritingDirection::Ltr, false);
    assert_eq!(laid(&mut h), (200.0, 100.0));
    let (note, grip) = (h.rect("note").unwrap(), h.rect("note-grip").unwrap());
    assert_eq!((grip.right(), grip.bottom()), (note.right(), note.bottom()));
    assert_eq!(h.cursor_at(grip.center().x, grip.center().y), Cursor::NwseResize);
    pull(&mut h, 50.0, 30.0);
    assert_eq!(laid(&mut h), (250.0, 130.0));
    pull(&mut h, -240.0, -120.0);
    assert_eq!(laid(&mut h), (60.0, 40.0));
    h.assert_clean();
}

#[test]
fn the_grip_waits_at_a_limit_until_the_pointer_is_back_over_it() {
    let mut h = note(WritingDirection::Ltr, false);
    let grip = h.rect("note-grip").unwrap().center();
    h.press_down(Selector::Point(grip.x, grip.y)).unwrap();
    for (to, height) in [(100.0, 200.0), (280.0, 300.0), (240.0, 300.0), (150.0, 250.0)] {
        h.drag_to(grip.x, grip.y + to).unwrap();
        let laid = laid(&mut h);
        assert!((laid.1 - height).abs() <= 8.0, "{to} from the press: {laid:?}");
    }
}

#[test]
fn a_box_held_back_by_its_parent_follows_the_pointer_from_where_it_is() {
    let mut h = note(WritingDirection::Ltr, false);
    h.send(size(480.0, 100.0));
    assert_eq!(laid(&mut h), (400.0, 100.0));
    pull(&mut h, -50.0, 0.0);
    assert_eq!(laid(&mut h), (350.0, 100.0));
    let grip = h.rect("note-grip").unwrap().center();
    h.press_down(Selector::Point(grip.x, grip.y)).unwrap();
    for step in 1..=4_u8 {
        h.drag_to(grip.x + 10.0 * f32::from(step), grip.y).unwrap();
    }
    assert_eq!(laid(&mut h), (390.0, 100.0));
    h.assert_clean();
}

#[test]
fn the_arrows_resize_from_the_grip_the_way_they_point() {
    let mut h = note(WritingDirection::Ltr, false);
    h.focus("note-grip").unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(laid(&mut h), (210.0, 150.0));
    let mut h = note(WritingDirection::Rtl, false);
    h.focus("note-grip").unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(laid(&mut h), (210.0, 100.0));
    assert!(h.tree().unwrap().deaf_tab_stops().is_empty());
}

#[test]
fn in_a_right_to_left_area_the_grip_is_at_the_left() {
    let mut h = note(WritingDirection::Rtl, false);
    let (note, grip) = (h.rect("note").unwrap(), h.rect("note-grip").unwrap());
    assert_eq!((grip.x, grip.bottom()), (note.x, note.bottom()));
    assert_eq!(h.cursor_at(grip.center().x, grip.center().y), Cursor::NeswResize);
    pull(&mut h, -40.0, 20.0);
    assert_eq!(laid(&mut h), (240.0, 120.0));
    assert_eq!(h.rect("note").unwrap().right(), note.right());
    h.assert_clean();
}

#[test]
fn a_box_resized_in_height_only_stays_as_wide_as_its_parent() {
    let mut h = note(WritingDirection::Ltr, true);
    assert_eq!(laid(&mut h), (400.0, 100.0));
    pull(&mut h, -100.0, 25.0);
    assert_eq!(laid(&mut h), (400.0, 125.0));
    h.focus("note-grip").unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(laid(&mut h), (400.0, 125.0));
    assert_eq!(h.app().size.width, 200.0);
    h.assert_clean();
}

#[test]
fn a_height_changed_alone_keeps_a_width_the_parent_has_no_room_for() {
    let mut h = note(WritingDirection::Ltr, false);
    h.send(size(480.0, 100.0));
    pull(&mut h, 0.0, 30.0);
    assert_eq!(h.app().size, size(480.0, 130.0));
    pull(&mut h, 5.0, 10.0);
    assert_eq!(h.app().size, size(480.0, 140.0), "no wider than the parent either");
    h.focus("note-grip").unwrap();
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    assert_eq!(h.app().size, size(480.0, 150.0));
    h.resize(600, 400);
    assert_eq!(laid(&mut h), (480.0, 150.0));
    h.assert_clean();
}
