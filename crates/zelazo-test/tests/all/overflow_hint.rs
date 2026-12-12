use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;

struct Name {
    one_line: bool,
}

impl App for Name {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let name = Element::text("name", "a rather long file name that cannot fit");
        let name = if self.one_line { name.ellipsis() } else { name };
        Element::container("box").width(60.0).height(20.0).child(name)
    }
}

#[test]
fn text_that_wraps_out_of_a_fixed_box_is_reported_with_the_ellipsis_hint_and_one_line_text_is_not() {
    let mut h = Harness::new(Name { one_line: false }).size(200, 100);
    let tree = h.tree().unwrap();
    let overflow = tree
        .diagnostics
        .iter()
        .find(|d| d.code == Code::ContentOverflows)
        .unwrap();
    assert!(
        overflow.hint.as_deref().is_some_and(|hint| hint.contains("ellipsis()")),
        "{overflow:?}"
    );

    let mut h = Harness::new(Name { one_line: true }).size(200, 100);
    let tree = h.tree().unwrap();
    let overflows: Vec<_> = tree
        .diagnostics
        .iter()
        .filter(|d| d.code == Code::ContentOverflows)
        .collect();
    assert!(overflows.is_empty(), "{overflows:?}");
}
