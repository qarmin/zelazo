//! A dialog with a body nobody planned for: nothing in it, one part, tiny windows, right to left.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_widgets::{DialogButton, checkbox, dialog, dialog_buttons};

struct Odd {
    rows: usize,
    buttons: bool,
    direction: WritingDirection,
}

impl App for Odd {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        cx.directed(self.direction, |cx| {
            let mut body: Vec<Element<()>> = (0..self.rows)
                .map(|row| checkbox(cx, &format!("row-{row}"), format!("Row {row}"), false).on_toggle(|_| ()))
                .collect();
            if self.buttons {
                body.push(dialog_buttons(cx, "odd", None, [(DialogButton::Ok, ())]));
            }
            Element::container("root").child(dialog(cx, "odd", "A title that is quite long for this", body))
        })
    }
}

#[test]
fn a_dialog_with_any_number_of_parts_is_clean_in_any_window() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        for (rows, buttons) in [(0, false), (0, true), (1, false), (1, true), (12, false), (12, true)] {
            for (width, height) in [(640, 480), (300, 160), (200, 120)] {
                let mut h = Harness::new(Odd {
                    rows,
                    buttons,
                    direction,
                })
                .size(width, height);
                let card = h.rect("odd").unwrap();
                let note = format!("{direction:?} {rows} {buttons} {width}x{height}: {card:?}");
                assert!(card.x >= 0.0 && card.right() <= width as f32, "{note}");
                assert!(card.y >= 0.0 && card.bottom() <= height as f32, "{note}");
                if buttons {
                    let ok = h.rect("odd-ok").unwrap();
                    assert!(ok.bottom() <= card.bottom(), "{note} {ok:?}");
                    h.click("odd-ok").unwrap();
                }
                if rows > 0 {
                    h.focus(format!("row-{}", rows - 1).as_str()).unwrap();
                    h.click(format!("row-{}", rows - 1).as_str()).unwrap();
                }
                h.assert_clean();
            }
        }
    }
}
