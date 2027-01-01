//! Content exactly as large as the box that scrolls it has nothing to scroll, whatever fractions the scale makes of it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_layout::ScrollBarLook;
use zelazo_test::Harness;
use zelazo_widgets::virtual_list;

/// Of a list, on each side.
const BORDER: f32 = 1.0;

struct Fits {
    rows: usize,
    row: f32,
    padding: f32,
}

impl App for Fits {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let height = self.rows as f32 * self.row;
        let row = |key: String| {
            Element::container(key).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.row),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
        };
        let list = Element::container("list")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(height),
                },
                shrink: 0.0,
                overflow_x: Overflow::Scroll,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children((0..self.rows).map(|index| row(format!("row-{index}"))));
        let many = virtual_list(cx, "many", "Many", self.rows, self.row)
            .height(height + 2.0 * BORDER)
            .build(|index| row(format!("item-{index}")));
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(self.padding),
                ..LayoutStyle::default()
            })
            .child(list)
            .child(many.width(150.3))
    }
}

#[test]
fn content_that_fits_exactly_has_no_scroll_range_at_any_scale() {
    for scale in [1.0, 1.1, 1.25, 1.333, 1.5, 1.75, 2.0] {
        for row in [7.0, 20.0, 20.3, 33.33] {
            for padding in [0.0, 3.0, 5.7] {
                let mut h = Harness::new(Fits { rows: 7, row, padding }).size(400, 900).scale(scale);
                for key in ["list", "many"] {
                    let placed = h.layout().unwrap().get(&key.into()).unwrap().clone();
                    let range = placed.scroll_range();
                    let what = format!("{key}, scale {scale}, rows of {row}, padding {padding}: {range:?}");
                    assert!(range.width == 0.0 && range.height == 0.0, "{what}");
                    assert!(placed.scroll_bars(ScrollBarLook::default()).is_empty(), "{what}");
                }
            }
        }
    }
}
