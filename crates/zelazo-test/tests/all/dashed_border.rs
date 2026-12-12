//! `Style::border_dash`: a dashed border (CSS `border-style: dashed`) inside the box, its corners rounded as the box's.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, LayoutStyle, Size, Style, Token};
use zelazo_test::Harness;

struct Boxes {
    dashed: bool,
}

impl App for Boxes {
    type Msg = bool;

    fn update(&mut self, dashed: bool) -> Task<bool> {
        self.dashed = dashed;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let style = Style {
            border: Some(Token::new("#ff0000")),
            radius: Some(Token::new("radius.md")),
            ..Style::default()
        }
        .border_width(2.0);
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                padding: zelazo_ir::Edges::all(10.0),
                ..LayoutStyle::default()
            })
            .child(
                Element::container("box")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(120.0),
                            height: Dimension::Px(40.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .style(if self.dashed {
                        style.border_dash(6.0, 6.0)
                    } else {
                        style
                    }),
            )
    }
}

fn red_along_the_top(h: &mut Harness<Boxes>) -> Vec<bool> {
    let rect = h.rect("box").expect("the box");
    let frame = h.frame().expect("a frame");
    (rect.x as u32 + 20..rect.x as u32 + 100)
        .map(|x| {
            frame
                .pixel(x, rect.y as u32)
                .is_some_and(|[r, g, ..]| r > 200 && g < 60)
        })
        .collect()
}

#[test]
fn a_dashed_border_lies_inside_the_box_in_dashes_and_gaps_and_a_solid_one_does_not() {
    let mut h = Harness::new(Boxes { dashed: false }).size(200, 100);
    let solid = red_along_the_top(&mut h);
    assert!(solid.iter().all(|red| *red), "a solid border is red all along");
    h.send(true);
    let dashed = red_along_the_top(&mut h);
    let reds = dashed.iter().filter(|red| **red).count();
    assert!(
        (30..=50).contains(&reds),
        "about half of the edge is dashes: {reds} of 80"
    );
    let switches = dashed.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(switches >= 10, "dashes and gaps take turns: {switches}");
    let rect = h.rect("box").unwrap();
    let frame = h.frame().unwrap();
    let above = frame.pixel(rect.x as u32 + 50, rect.y as u32 - 1);
    assert!(
        above.is_some_and(|[r, g, ..]| !(r > 200 && g < 60)),
        "nothing out of the box"
    );
    assert!(h.failures().unwrap().is_empty());
}
