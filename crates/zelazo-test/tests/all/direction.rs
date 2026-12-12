//! A right-to-left subtree: its rows start at the right and its text takes the direction.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_widgets::{column, row};

struct Badges;

impl App for Badges {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let badges = |cx: &ViewCx, key: &str| {
            row(
                cx,
                key,
                Space::Sm,
                [
                    Element::text(format!("{key}-name"), "Inbox"),
                    Element::text(format!("{key}-count"), "999+"),
                ],
            )
        };
        column(
            cx,
            "page",
            Space::Md,
            [
                badges(cx, "ltr"),
                cx.directed(WritingDirection::Rtl, |cx| badges(cx, "rtl")),
            ],
        )
    }
}

#[test]
fn a_right_to_left_subtree_starts_its_rows_at_the_right_and_sets_its_text_so() {
    let mut h = Harness::new(Badges).size(300, 200);
    assert!(h.rect("ltr-name").unwrap().x < h.rect("ltr-count").unwrap().x);
    assert!(
        h.rect("rtl-name").unwrap().x > h.rect("rtl-count").unwrap().x,
        "the first child at the right"
    );
    let (list, _) = h.display_list().unwrap();
    let direction = |key: &str| {
        list.commands.iter().find_map(|command| match &command.op {
            Op::Text { placement, .. } if command.key.as_str() == key => Some(placement.direction),
            _ => None,
        })
    };
    assert_eq!(direction("rtl-count"), Some(Some(WritingDirection::Rtl)));
    assert_eq!(direction("ltr-count"), Some(None));
    h.assert_clean();
}
