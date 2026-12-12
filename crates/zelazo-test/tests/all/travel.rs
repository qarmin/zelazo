//! `Style::travels`: a node with a motion of its own that is laid out somewhere else and at another size (moved into
//! another box) goes there from its old box instead of jumping, as a shared element does.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size, Style};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_test::Harness;

struct Label {
    small: bool,
}

impl App for Label {
    type Msg = bool;

    fn update(&mut self, small: bool) -> Task<bool> {
        self.small = small;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let (width, height) = if self.small { (60.0, 20.0) } else { (120.0, 40.0) };
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .travels();
        style.effects.motion = Some("motion.quick".into());
        let label = Element::container("label")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(width),
                    height: Dimension::Px(height),
                },
                ..LayoutStyle::default()
            })
            .style(style);
        let slot = |key: &str| {
            Element::container(key).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(100.0),
                },
                ..LayoutStyle::default()
            })
        };
        let (top, bottom) = if self.small {
            (slot("top"), slot("bottom").child(label))
        } else {
            (slot("top").child(label), slot("bottom"))
        };
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(top)
            .child(bottom)
    }
}

fn drawn(h: &mut Harness<Label>) -> Rect {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == "label" => Some(rect),
            _ => None,
        })
        .expect("the label's fill")
}

fn centre(rect: Rect) -> (f32, f32) {
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

#[test]
fn a_node_moved_into_another_box_travels_there_from_its_old_box() {
    let mut h = Harness::new(Label { small: false }).size(400, 300);
    let old = drawn(&mut h);
    assert_eq!(h.next_animation_ms(), None, "nothing moves at first");
    h.send(true);
    let new = h.rect("label").unwrap();
    let first = drawn(&mut h);
    assert_eq!(centre(first), centre(old), "it starts where it was");
    assert!(
        (first.width - old.width).abs() < 0.01,
        "and as large as it was: {first:?}"
    );
    assert!(h.next_animation_ms().is_some(), "a frame is wanted while it travels");
    h.clock().advance(40);
    let between = drawn(&mut h);
    assert!(
        centre(between).1 > centre(old).1 && centre(between).1 < centre(new).1,
        "on its way: {between:?}"
    );
    assert!(between.width < old.width && between.width > new.width);
    h.clock().advance(100);
    assert_eq!(drawn(&mut h), new, "in its new box");
    assert_eq!(h.next_animation_ms(), None, "done");
    h.send(false);
    assert_eq!(centre(drawn(&mut h)), centre(new), "and back the other way");
    h.clock().advance(200);
    assert_eq!(drawn(&mut h), old);
    h.assert_clean();
}
