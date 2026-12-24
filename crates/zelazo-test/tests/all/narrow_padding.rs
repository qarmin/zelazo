//! Boxes narrower than their own padding: what is as wide as their inside gets nothing, and less than nothing breaks nothing.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Size, Style, TextOverflow};
use zelazo_test::Harness;
use zelazo_widgets::label;

struct Squeezed {
    overflow: TextOverflow,
    height: Dimension,
}

impl App for Squeezed {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let text = |key: String| label::<()>(&key, "Some words").style(Style::default().text_overflow(self.overflow));
        let padded = |direction| LayoutStyle {
            direction,
            size: Size {
                width: Dimension::Px(10.0),
                height: self.height,
            },
            padding: Edges::all(20.0),
            ..LayoutStyle::default()
        };
        let whole = LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            ..LayoutStyle::default()
        };
        let mut wide = whole.clone();
        wide.size.height = Dimension::Auto;
        let column = LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        };
        let boxes = [FlexDirection::Row, FlexDirection::Column].into_iter().enumerate();
        Element::container("root")
            .layout(column)
            .with_children(boxes.map(|(at, direction)| {
                let inner = Element::container(NodeKey::formatted(format_args!("inner-{at}")));
                Element::container(NodeKey::formatted(format_args!("box-{at}")))
                    .layout(padded(direction))
                    .with_children([
                        text(format!("text-{at}")),
                        text(format!("wide-{at}")).layout(wide.clone()),
                        text(format!("whole-{at}")).layout(whole.clone()),
                        text(format!("own-{at}")).layout(padded(direction)),
                        inner.layout(wide.clone()).child(text(format!("deep-{at}"))),
                    ])
            }))
    }
}

#[test]
fn a_box_narrower_than_its_padding_lays_its_children_out() {
    for overflow in [
        TextOverflow::Wrap,
        TextOverflow::Clip,
        TextOverflow::Ellipsis,
        TextOverflow::EllipsisMiddle,
        TextOverflow::EllipsisAfter(std::num::NonZeroU8::MIN),
        TextOverflow::Visible,
    ] {
        for height in [Dimension::Auto, Dimension::Px(10.0)] {
            let mut h = Harness::new(Squeezed { overflow, height }).size(300, 200);
            for key in ["text", "wide", "whole", "own", "inner", "deep"] {
                for at in 0..2 {
                    let key = NodeKey::formatted(format_args!("{key}-{at}"));
                    let rect = h.layout().unwrap().get(&key).unwrap().rect;
                    let sound = rect.width >= 0.0 && rect.height >= 0.0;
                    assert!(sound, "{overflow:?} {height:?} {key} {rect:?}");
                }
            }
        }
    }
}
