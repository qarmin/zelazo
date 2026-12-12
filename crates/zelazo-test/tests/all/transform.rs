//! `Style::translate` and `Style::scale`: a node and its subtree drawn moved and scaled about the middle of its box,
//! layout untouched and the pointer finding it where it is drawn, the clips inside moving with it and the one holding it from outside staying; with
//! a motion of its own the node moves to a new transform over the motion on the application clock.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Overflow, Size, Style};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_test::Harness;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    x: f32,
    y: f32,
    scale: f32,
}

struct Card {
    look: Look,
    motion: bool,
    clicks: usize,
}

impl App for Card {
    type Msg = Option<Look>;

    fn update(&mut self, msg: Option<Look>) -> Task<Option<Look>> {
        match msg {
            Some(look) => self.look = look,
            None => self.clicks += 1,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Option<Look>> {
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .translate(self.look.x, self.look.y)
        .scale(self.look.scale);
        if self.motion {
            style.effects.motion = Some("motion.quick".into());
        }
        let sized = |key: &str, width: f32, height: f32| {
            Element::container(key).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Px(height),
                },
                ..LayoutStyle::default()
            })
        };
        let inner = sized("inner", 20.0, 10.0).style(Style {
            fill: Some("#00ff00".into()),
            ..Style::default()
        });
        let card = sized("card", 100.0, 40.0)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(40.0),
                },
                padding: Edges::all(10.0),
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(style)
            .on_press(None)
            .child(inner);
        let frame = sized("frame", 300.0, 200.0)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(300.0),
                    height: Dimension::Px(200.0),
                },
                padding: Edges::all(50.0),
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .child(card);
        Element::container("root").child(frame)
    }
}

const REST: Look = Look {
    x: 0.0,
    y: 0.0,
    scale: 1.0,
};

fn card(look: Look, motion: bool) -> Harness<Card> {
    Harness::new(Card {
        look,
        motion,
        clicks: 0,
    })
    .size(400, 300)
}

/// The rectangle and clip of a node's fill as drawn.
fn drawn(h: &mut Harness<Card>, key: &str) -> (Rect, Option<Rect>) {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == key => Some((rect, command.clip)),
            _ => None,
        })
        .expect("the fill")
}

#[test]
fn a_translated_node_draws_its_subtree_moved_keeps_its_box_for_layout_and_is_found_where_it_is_drawn() {
    let mut h = card(
        Look {
            x: 30.0,
            y: -20.0,
            scale: 1.0,
        },
        false,
    );
    let laid = h.rect("card").expect("the card");
    let (card_rect, card_clip) = drawn(&mut h, "card");
    assert_eq!(card_rect, Rect::new(laid.x + 30.0, laid.y - 20.0, 100.0, 40.0));
    assert_eq!(
        card_clip,
        Some(Rect::new(0.0, 0.0, 300.0, 200.0)),
        "the frame's clip holds it from outside"
    );
    let inner = h.rect("inner").expect("the inner box");
    let (inner_rect, inner_clip) = drawn(&mut h, "inner");
    assert_eq!(inner_rect, Rect::new(inner.x + 30.0, inner.y - 20.0, 20.0, 10.0));
    assert_eq!(
        inner_clip,
        Some(Rect::new(laid.x + 30.0, laid.y - 20.0, 100.0, 40.0)),
        "the card's own clip moves with it, the frame's stays"
    );
    h.click("card").unwrap();
    assert_eq!(h.app().clicks, 1, "a press by key lands where the card is drawn");
    h.click((laid.x + 120.0, laid.y - 15.0)).unwrap();
    assert_eq!(h.app().clicks, 2, "drawn there, outside its box");
    h.click((laid.x + 10.0, laid.y + 30.0)).unwrap();
    assert_eq!(h.app().clicks, 2, "in its box, where it is not drawn");
    h.click(zelazo_test::Selector::at("card", 5.0, 5.0)).unwrap();
    assert_eq!(h.app().clicks, 3, "a point of the card is where the card is drawn");
    let frame = h.frame().unwrap();
    let red_at = |x: f32, y: f32| {
        frame
            .pixel(x as u32, y as u32)
            .is_some_and(|[r, g, ..]| r > 200 && g < 60)
    };
    assert!(red_at(laid.x + 95.0, laid.y + 5.0), "drawn moved right");
    assert!(!red_at(laid.x + 5.0, laid.y + 35.0), "and up");
    h.assert_clean();
}

#[test]
fn a_scaled_node_grows_about_the_middle_of_its_box_with_everything_in_it() {
    let mut h = card(
        Look {
            x: 0.0,
            y: 0.0,
            scale: 1.5,
        },
        false,
    );
    let laid = h.rect("card").unwrap();
    let (card_rect, _) = drawn(&mut h, "card");
    assert_eq!(card_rect, Rect::new(laid.x - 25.0, laid.y - 10.0, 150.0, 60.0));
    let inner = h.rect("inner").unwrap();
    let (inner_rect, _) = drawn(&mut h, "inner");
    let middle = (laid.x + 50.0, laid.y + 20.0);
    assert_eq!(
        inner_rect,
        Rect::new(
            middle.0 + (inner.x - middle.0) * 1.5,
            middle.1 + (inner.y - middle.1) * 1.5,
            30.0,
            15.0
        )
    );
    h.click((laid.x - 20.0, laid.y - 5.0)).unwrap();
    assert_eq!(h.app().clicks, 1, "the pointer finds it where it grew to");
    h.assert_clean();
}

#[test]
fn a_node_with_a_motion_moves_to_a_new_transform_over_the_motion_and_then_rests() {
    let mut h = card(REST, true);
    let laid = h.rect("card").unwrap();
    assert_eq!(drawn(&mut h, "card").0.x, laid.x);
    assert_eq!(h.next_animation_ms(), None, "nothing moves at rest");
    let away = Look {
        x: 100.0,
        y: 0.0,
        scale: 1.0,
    };
    h.send(Some(away));
    assert_eq!(drawn(&mut h, "card").0.x, laid.x, "it starts where it was");
    assert!(h.next_animation_ms().is_some(), "a frame is wanted while it moves");
    h.clock().advance(40);
    let (card_rect, _) = drawn(&mut h, "card");
    let (inner_rect, _) = drawn(&mut h, "inner");
    assert!(
        card_rect.x > laid.x + 10.0 && card_rect.x < laid.x + 100.0,
        "on its way: {card_rect:?}"
    );
    assert_eq!(inner_rect.x - card_rect.x, 10.0, "its subtree moves with it");
    h.clock().advance(100);
    assert_eq!(drawn(&mut h, "card").0.x, laid.x + 100.0);
    assert_eq!(h.next_animation_ms(), None, "done: no more frames");

    h.send(Some(REST));
    assert_eq!(drawn(&mut h, "card").0.x, laid.x + 100.0, "it starts where it was");
    h.clock().advance(40);
    let back = drawn(&mut h, "card").0.x;
    assert!(
        back > laid.x && back < laid.x + 100.0,
        "back to no transform moves too: {back}"
    );
    h.clock().advance(100);
    assert_eq!(drawn(&mut h, "card").0.x, laid.x);
    h.assert_clean();
}

#[test]
fn without_a_motion_a_new_transform_is_there_at_once() {
    let mut h = card(REST, false);
    let laid = h.rect("card").unwrap();
    h.send(Some(Look {
        x: 0.0,
        y: 0.0,
        scale: 0.5,
    }));
    assert_eq!(
        drawn(&mut h, "card").0,
        Rect::new(laid.x + 25.0, laid.y + 10.0, 50.0, 20.0)
    );
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}

#[test]
fn on_a_display_twice_as_dense_a_node_moves_by_twice_as_many_pixels() {
    let mut h = card(REST, true).size(800, 600);
    h.set_scale(2.0);
    let laid = h.rect("card").unwrap();
    assert_eq!(drawn(&mut h, "card").0.x, laid.x * 2.0);
    h.send(Some(Look {
        x: 100.0,
        y: 0.0,
        scale: 1.0,
    }));
    assert_eq!(drawn(&mut h, "card").0.x, laid.x * 2.0, "it starts where it was");
    h.clock().advance(40);
    let between = drawn(&mut h, "card").0.x;
    assert!(between > laid.x * 2.0 && between < (laid.x + 100.0) * 2.0, "{between}");
    h.clock().advance(100);
    assert_eq!(
        drawn(&mut h, "card").0,
        Rect::new((laid.x + 100.0) * 2.0, laid.y * 2.0, 200.0, 80.0)
    );
    h.assert_clean();
}
