//! `Style::border_gap`: a border open along part of its top edge (the outline of a text field around its floating
//! label), the rest of it drawn as without the gap.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, LayoutStyle, Size, Style, Token};
use zelazo_test::Harness;

struct Field {
    gap: Option<[f32; 2]>,
}

impl App for Field {
    type Msg = Option<[f32; 2]>;

    fn update(&mut self, gap: Option<[f32; 2]>) -> Task<Self::Msg> {
        self.gap = gap;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Self::Msg> {
        let style = Style {
            border: Some(Token::new("#ff0000")),
            radius: Some(Token::new("radius.md")),
            ..Style::default()
        }
        .border_width(2.0);
        let style = match self.gap {
            Some([start, length]) => style.border_gap(start, length),
            None => style,
        };
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                padding: zelazo_ir::Edges::all(10.0),
                ..LayoutStyle::default()
            })
            .child(
                Element::container("field")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(120.0),
                            height: Dimension::Px(40.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .style(style),
            )
    }
}

fn red_at(h: &mut Harness<Field>, x: f32, y: f32) -> bool {
    let rect = h.rect("field").expect("the field");
    let frame = h.frame().expect("a frame");
    frame
        .pixel((rect.x + x) as u32, (rect.y + y) as u32)
        .is_some_and(|[r, g, ..]| r > 200 && g < 60)
}

#[test]
fn a_border_with_a_gap_is_open_there_and_drawn_elsewhere() {
    let mut h = Harness::new(Field { gap: None }).size(200, 100);
    assert!(
        (20..100).all(|x| red_at(&mut h, x as f32, 0.0)),
        "closed all along the top"
    );
    h.send(Some([30.0, 40.0]));
    assert!((31..69).all(|x| !red_at(&mut h, x as f32, 0.0)), "open in the gap");
    assert!((14..29).all(|x| red_at(&mut h, x as f32, 0.0)), "drawn left of the gap");
    assert!(
        (71..106).all(|x| red_at(&mut h, x as f32, 0.0)),
        "drawn right of the gap"
    );
    assert!(
        (20..100).all(|x| red_at(&mut h, x as f32, 39.0)),
        "the bottom edge as before"
    );
    assert!(
        (14..26).all(|y| red_at(&mut h, 0.0, y as f32) && red_at(&mut h, 119.0, y as f32)),
        "and the sides"
    );
    h.send(Some([-10.0, 500.0]));
    assert!(
        (20..100).all(|x| !red_at(&mut h, x as f32, 0.0)),
        "a gap longer than the edge opens all of it"
    );
    assert!(red_at(&mut h, 0.0, 20.0), "but not the sides");
    assert!(h.failures().unwrap().is_empty());
}
