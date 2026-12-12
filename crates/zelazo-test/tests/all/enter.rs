//! `Style::enter_from` and `enter_scale`: a node with a motion of its own that appears is drawn moved or scaled
//! first and moves to its place over the motion, as its colors fade in; what is there when the window opens does not.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_test::Harness;

struct Toast {
    shown: bool,
}

impl App for Toast {
    type Msg = bool;

    fn update(&mut self, shown: bool) -> Task<bool> {
        self.shown = shown;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .enter_from(0.0, 40.0)
        .enter_scale(0.5);
        style.effects.motion = Some("motion.quick".into());
        let toast = Element::container("toast")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(120.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(style);
        let root = Element::container("root");
        if self.shown { root.child(toast) } else { root }
    }
}

fn drawn(h: &mut Harness<Toast>) -> Rect {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == "toast" => Some(rect),
            _ => None,
        })
        .expect("the toast's fill")
}

#[test]
fn a_node_that_appears_moves_in_from_where_it_enters() {
    let mut h = Harness::new(Toast { shown: false }).size(400, 300);
    h.frame().unwrap();
    h.send(true);
    let laid = h.rect("toast").unwrap();
    let first = drawn(&mut h);
    assert_eq!(first.width, laid.width * 0.5, "it starts at half its size");
    assert_eq!(
        first.y + first.height / 2.0,
        laid.y + laid.height / 2.0 + 40.0,
        "and 40 below its place"
    );
    assert!(h.next_animation_ms().is_some(), "a frame is wanted while it moves");
    h.clock().advance(40);
    let between = drawn(&mut h);
    assert!(between.y > laid.y && between.y < first.y, "on its way: {between:?}");
    h.clock().advance(100);
    assert_eq!(drawn(&mut h), laid, "in its place");
    assert_eq!(h.next_animation_ms(), None, "done: no more frames");
    h.assert_clean();
}

#[test]
fn what_is_there_when_the_window_opens_does_not_move_in() {
    let mut h = Harness::new(Toast { shown: true }).size(400, 300);
    assert_eq!(drawn(&mut h), h.rect("toast").unwrap());
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}
