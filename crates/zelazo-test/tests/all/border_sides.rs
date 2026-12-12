//! `Style::border_sides`: a border along chosen sides only, reaching the edge of the box at a square corner.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Corners, Dimension, LayoutStyle, Side, Size, Style, Token};
use zelazo_test::Harness;

struct Field {
    sides: Option<[Side; 2]>,
    corners: Corners,
}

impl App for Field {
    type Msg = (Option<[Side; 2]>, Corners);

    fn update(&mut self, (sides, corners): Self::Msg) -> Task<Self::Msg> {
        self.sides = sides;
        self.corners = corners;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Self::Msg> {
        let style = Style {
            border: Some(Token::new("#ff0000")),
            radius: Some(Token::new("12")),
            ..Style::default()
        }
        .border_width(2.0)
        .corners(self.corners.clone());
        let style = match self.sides {
            Some([first, last]) => style.border_sides(first, last),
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

fn edges(h: &mut Harness<Field>) -> [bool; 4] {
    [
        (20..100).any(|x| red_at(h, x as f32, 0.0)),
        (16..24).any(|y| red_at(h, 119.0, y as f32)),
        (20..100).any(|x| red_at(h, x as f32, 39.0)),
        (16..24).any(|y| red_at(h, 0.0, y as f32)),
    ]
}

#[test]
fn a_border_along_one_side_reaches_the_corners_of_a_square_box() {
    let mut h = Harness::new(Field {
        sides: None,
        corners: Corners::NONE,
    })
    .size(200, 100);
    assert_eq!(edges(&mut h), [true; 4], "all around without sides");
    h.send((Some([Side::Bottom, Side::Bottom]), Corners::NONE));
    assert_eq!(edges(&mut h), [false, false, true, false]);
    assert!(
        (0..120).all(|x| red_at(&mut h, x as f32, 39.0) && red_at(&mut h, x as f32, 38.0)),
        "the whole bottom, two pixels thick"
    );
    assert!(!red_at(&mut h, 0.0, 37.0) && !red_at(&mut h, 119.0, 37.0), "no more");
    h.send((Some([Side::Right, Side::Left]), Corners::NONE));
    assert_eq!(edges(&mut h), [false, true, true, true]);
    assert!(
        red_at(&mut h, 0.0, 0.0) && red_at(&mut h, 119.0, 0.0),
        "the sides up to the top"
    );
    h.send((Some([Side::Bottom, Side::Right]), Corners::NONE));
    assert_eq!(edges(&mut h), [true; 4], "four sides go all around");
    assert!(h.failures().unwrap().is_empty());
}

#[test]
fn a_rounded_corner_at_an_open_end_is_drawn_halfway() {
    let mut h = Harness::new(Field {
        sides: Some([Side::Left, Side::Top]),
        corners: Corners::ALL,
    })
    .size(200, 100);
    assert_eq!(edges(&mut h), [true, false, false, true]);
    assert!(red_at(&mut h, 3.0, 4.0), "the corner between them");
    assert!(
        red_at(&mut h, 0.0, 28.0) && red_at(&mut h, 2.0, 33.0),
        "the left side into its corner"
    );
    assert!(!red_at(&mut h, 6.0, 37.0), "but not the far half of it");
    assert!(
        red_at(&mut h, 106.0, 0.0) && red_at(&mut h, 113.0, 2.0),
        "the top into its corner"
    );
    assert!(!red_at(&mut h, 119.0, 10.0), "nor of the corner after the top");
    assert!(h.failures().unwrap().is_empty());
}
