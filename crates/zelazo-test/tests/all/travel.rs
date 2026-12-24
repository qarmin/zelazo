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

fn drawn<A: App>(h: &mut Harness<A>) -> Rect {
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

/// A travelling box in a page that scrolls, further down when `lower`.
struct Page {
    lower: bool,
}

impl App for Page {
    type Msg = bool;

    fn update(&mut self, lower: bool) -> Task<bool> {
        self.lower = lower;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let sized = |width: f32, height: f32| LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .travels();
        style.effects.motion = Some("motion.quick".into());
        let space = |key: &str, height: f32| Element::container(key).layout(sized(50.0, height));
        Element::container("page")
            .role(zelazo_ir::Role::ScrollView)
            .layout(LayoutStyle {
                overflow_y: zelazo_ir::Overflow::Scroll,
                ..sized(200.0, 200.0)
            })
            .with_children([
                space("above", if self.lower { 140.0 } else { 100.0 }),
                Element::container("label").layout(sized(60.0, 20.0)).style(style),
                space("below", 600.0),
            ])
    }
}

#[test]
fn a_node_that_only_scrolls_goes_along_with_the_page_and_still_travels_when_it_moves_too() {
    for scale in [1.0, 1.5] {
        let mut h = Harness::new(Page { lower: false }).size(300, 300).scale(scale);
        let y = |h: &mut Harness<Page>| drawn(h).y / scale;
        assert_eq!(y(&mut h), 100.0);
        h.scroll("page", 0.0, 30.0).unwrap();
        assert_eq!(y(&mut h), 70.0, "at once");
        assert_eq!(h.next_animation_ms(), None);
        h.scroll("page", 0.0, 20.0).unwrap();
        h.send(true);
        assert_eq!(y(&mut h), 50.0, "from where the scroll took it");
        h.clock().advance(40);
        let between = y(&mut h);
        assert!(between > 50.0 && between < 90.0, "{between}");
        h.clock().advance(100);
        assert_eq!(y(&mut h), 90.0);
    }
}
