//! A view that asked how large one node is does not get built again for the size of another.

use zelazo_app::{App, BuildCause, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt as _, column, label, text_input, virtual_list};

/// A list that asks for its own height, and a field that comes above it.
struct Page {
    filter: Option<String>,
    focused: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Show,
    Typed(String),
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.filter = Some(match msg {
            Msg::Show => String::new(),
            Msg::Typed(text) => text,
        });
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let filter = self.filter.as_ref().map(|filter| {
            if self.focused {
                cx.focus_on_show("filter");
            }
            text_input(cx, "filter", "Filter", filter.clone())
                .build()
                .on_input(Msg::Typed)
        });
        let list = virtual_list(cx, "list", "List", 100, 24.0)
            .build(|index| label(&format!("row-{index}"), format!("Row {index}")));
        let list = Element::container("box").child(list).layout(LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(200.0),
            },
            ..LayoutStyle::default()
        });
        column(cx, "page", Space::Sm, filter.into_iter().chain([list]))
    }
}

fn builds_when_the_field_comes(focused: bool) -> Vec<(BuildCause, u64)> {
    let page = Page { filter: None, focused };
    let mut h = Harness::new(page).size(300, 300);
    h.frame().expect("a frame");
    h.send(Msg::Show);
    h.assert_clean();
    let views = h.stats().expect("a frame").views;
    views.iter().map(|build| (build.cause, build.count)).collect()
}

#[test]
fn a_field_newly_in_sight_costs_one_build_beside_a_list_that_reads_its_size() {
    assert_eq!(builds_when_the_field_comes(false), [(BuildCause::State, 1)]);
}

#[test]
fn an_empty_field_that_takes_the_focus_is_not_built_for_its_own_width() {
    let builds = builds_when_the_field_comes(true);
    assert!(builds.iter().all(|(cause, _)| *cause != BuildCause::Size), "{builds:?}");
}
