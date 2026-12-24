//! A bar that shows or widens under the pointer does so over everything in its node, the bar itself too.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{FlexDirection, LayoutStyle, Overflow, Role};
use zelazo_scene::{Op, Part};
use zelazo_test::Harness;

/// A list of texts nobody can press beside an empty half of the window.
struct Texts;

impl App for Texts {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let rows = (0..60).map(|row| {
            Element::new(format!("row-{row}"), Role::ListItem)
                .height(20.0)
                .child(Element::text(format!("text-{row}"), format!("Row {row}")))
        });
        let list = Element::new("list", Role::List)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .width(150.0)
            .height(300.0)
            .with_children(rows);
        Element::container("root").child(list)
    }
}

fn harness() -> Harness<Texts> {
    let theme = "format = 1\nname = \"bars\"\nextends = \"dark\"\n[color]\nscroll_bar_idle = \"#00000000\"\n[space]\nscroll_bar = 4\nscroll_bar_hover = 10\n";
    Harness::new(Texts)
        .theme(zelazo_theme::load(theme).expect("a valid theme").theme)
        .size(300, 300)
}

fn bar_width(h: &mut Harness<Texts>) -> Option<f32> {
    let (list, _) = h.display_list().expect("a frame");
    let bar = list
        .commands
        .iter()
        .find(|command| command.part == Part::VerticalScrollBar)?;
    match &bar.op {
        Op::Fill { rect, .. } => Some(rect.width),
        _ => None,
    }
}

#[test]
fn a_bar_stays_wide_while_the_pointer_is_on_it() {
    let mut h = harness();
    assert_eq!(bar_width(&mut h), None);
    h.hover((146.0, 5.0)).unwrap();
    assert_eq!(h.runtime().ui().hover, None, "no row behind the bar is hovered");
    assert_eq!(bar_width(&mut h), Some(10.0));
    h.pointer_leave();
    assert_eq!(bar_width(&mut h), None);
}

#[test]
fn a_bar_shows_while_the_pointer_is_over_texts_that_nothing_hears() {
    let mut h = harness();
    h.hover((20.0, 50.0)).unwrap();
    assert_eq!(bar_width(&mut h), Some(10.0));
    h.hover((250.0, 50.0)).unwrap();
    assert_eq!(bar_width(&mut h), None);
}

#[test]
fn a_move_that_changes_no_hovered_node_still_comes_onto_the_bar() {
    let mut h = harness();
    h.hover((250.0, 50.0)).unwrap();
    assert_eq!(bar_width(&mut h), None);
    h.pointer_moved_within(146.0, 5.0).unwrap();
    assert_eq!(bar_width(&mut h), Some(10.0));
}
