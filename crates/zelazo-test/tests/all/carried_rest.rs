//! Something carried that stays over a closed thing opens it (`Element::on_drag_rest`): a section, a tab, a branch.

use zelazo_app::{App, DRAG_REST_MS, DragOver, Element, Space, Task, ViewCx};
use zelazo_ir::{Cursor, Dimension, LayoutStyle, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{TreeInput, TreeRow, button, collapsing, column, label, tabs, tree_view};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Section,
    Tab(usize),
    Tree(TreeInput),
    /// What the page around everything hears.
    Page(DragOver),
    Dropped,
    Nothing,
}

#[derive(Default)]
struct Desk {
    open: bool,
    disabled: bool,
    tab: usize,
    expanded: bool,
    dropped: usize,
    log: Vec<Msg>,
}

fn tree_row(label: &str, depth: usize, has_children: bool, expanded: bool) -> TreeRow {
    TreeRow {
        id: label.to_owned(),
        label: label.to_owned(),
        depth,
        has_children,
        expanded,
    }
}

fn basket(key: &'static str) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(30.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .on_drag_over(|drag| matches!(drag, DragOver::Dropped(_)).then_some(Msg::Dropped))
}

impl App for Desk {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match &msg {
            Msg::Section => self.open = !self.open,
            Msg::Tab(tab) => self.tab = *tab,
            Msg::Tree(TreeInput::Toggle(0)) => self.expanded = !self.expanded,
            Msg::Dropped => self.dropped += 1,
            Msg::Tree(_) | Msg::Page(_) | Msg::Nothing => {}
        }
        if !matches!(msg, Msg::Page(DragOver::Over(_))) {
            self.log.push(msg);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = vec![tree_row("Folder", 0, true, self.expanded)];
        if self.expanded {
            rows.push(tree_row("Inside", 1, false, false));
        }
        rows.push(tree_row("File", 0, false, false));
        let content = label("content", if self.tab == 0 { "first" } else { "second" });
        column(
            cx,
            "desk",
            Space::Sm,
            [
                button(cx, "thing", "Thing").on_press(Msg::Nothing).carries(),
                collapsing(cx, "section", "Section", self.open, Msg::Section, || basket("basket")),
                tabs(cx, "tabs", ["One", "Two"], self.tab)
                    .disabled(self.disabled)
                    .on_select(content, Msg::Tab),
                tree_view(cx, "tree", "Tree", &rows)
                    .height(100.0)
                    .disabled(self.disabled)
                    .build(Msg::Tree),
            ],
        )
        .on_drag_over(|drag| Some(Msg::Page(drag.clone())))
    }
}

fn desk(app: Desk) -> Harness<Desk> {
    Harness::new(app).size(320, 480)
}

fn middle(h: &mut Harness<Desk>, key: &str) -> (f32, f32) {
    let center = h.rect(key).expect("a node").center();
    (center.x, center.y)
}

/// The button goes down on the thing and the pointer over the node.
fn carry(h: &mut Harness<Desk>, to: &str) -> (f32, f32) {
    let from = middle(h, "thing");
    let to = middle(h, to);
    h.press_down(Selector::Point(from.0, from.1)).expect("a press");
    h.drag_to(to.0, to.1).expect("a drag");
    to
}

#[test]
fn a_closed_section_opens_once_and_takes_what_is_let_go_in_it() {
    let mut h = desk(Desk::default());
    let (x, y) = carry(&mut h, "section-header");
    h.advance(DRAG_REST_MS - 1);
    assert!(!h.app().open);
    assert_eq!(h.cursor(), Cursor::Grabbing, "the page around takes it as before");
    h.advance(1);
    assert!(h.app().open);
    h.advance(10 * DRAG_REST_MS);
    assert_eq!(h.app().log, [Msg::Section], "told once, however long it stays");
    let inside = middle(&mut h, "basket");
    h.drag_to(x, y + 1.0).unwrap();
    h.drag_to(inside.0, inside.1).unwrap();
    h.release(Selector::Point(inside.0, inside.1)).unwrap();
    assert_eq!(h.app().dropped, 1);
    h.advance(10 * DRAG_REST_MS);
    assert!(h.app().open, "nothing is carried any more");
    h.assert_clean();
}

#[test]
fn a_tab_is_selected_and_a_branch_opens() {
    let mut h = desk(Desk::default());
    carry(&mut h, "tabs-tab-1");
    h.advance(DRAG_REST_MS);
    assert_eq!((h.app().tab, h.text("content").as_deref()), (1, Some("second")));
    let (x, y) = middle(&mut h, "tree-row-0");
    h.drag_to(x, y).unwrap();
    h.advance(DRAG_REST_MS);
    assert!(h.app().expanded);
    assert_eq!(h.text("tree-row-1-label").as_deref(), Some("Inside"));
    h.advance(DRAG_REST_MS);
    assert_eq!(h.app().log, [Msg::Tab(1), Msg::Tree(TreeInput::Toggle(0))]);
}

#[test]
fn one_that_only_passes_or_ends_there_opens_nothing() {
    let mut h = desk(Desk::default());
    let (x, y) = carry(&mut h, "section-header");
    h.advance(DRAG_REST_MS - 100);
    let thing = middle(&mut h, "thing");
    h.drag_to(thing.0, thing.1).unwrap();
    h.advance(DRAG_REST_MS);
    h.drag_to(x, y).unwrap();
    h.advance(DRAG_REST_MS - 100);
    assert!(!h.app().open, "it counts anew when it comes back");
    h.release(Selector::Point(x, y)).unwrap();
    h.advance(DRAG_REST_MS);
    assert!(!h.app().open);
}

#[test]
fn a_plain_pointer_and_disabled_tabs_and_trees_open_nothing() {
    let mut h = desk(Desk::default());
    h.hover("section-header").unwrap();
    h.advance(2 * DRAG_REST_MS);
    assert!(!h.app().open);
    for closed in ["tabs-tab-1", "tree-row-0"] {
        let mut h = desk(Desk {
            disabled: true,
            ..Desk::default()
        });
        carry(&mut h, closed);
        h.advance(2 * DRAG_REST_MS);
        assert_eq!((h.app().tab, h.app().expanded), (0, false), "{closed}");
    }
}
