//! What the explorer says of controls that do nothing, cannot be reached or hear only a hold.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Role, Size};
use zelazo_test::{Explore, Harness, Problem, Rule};
use zelazo_widgets::{ElementExt, TreeInput, TreeRow, button, column, label, text_input, tree_view};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Press,
}

#[derive(Default)]
struct Dead {
    beside_a_field: bool,
}

impl App for Dead {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        // A press is heard on the way down, the application ignores it and the node shows no state of its own.
        let nothing = Element::new("nothing", Role::Button)
            .named("Nothing")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .on_pointer_down(|_| Msg::Press);
        if self.beside_a_field {
            // A press on the button takes the focus and with it the caret from the field.
            let field = text_input(cx, "field", "Field", "").build().on_input(|_| Msg::Press);
            column(cx, "root", Space::Md, [nothing, field])
        } else {
            column(cx, "root", Space::Md, [nothing])
        }
    }
}

#[test]
fn a_control_that_never_does_anything_is_a_warning_not_an_error() {
    let mut h = Harness::new(Dead::default()).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(60).blind_percent(0)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    let warning = report.warnings().next().expect("the dead button is reported");
    assert_eq!(
        (warning.rule, warning.node.as_ref().map(zelazo_ir::NodeKey::as_str)),
        (Rule::DeadControl, Some("nothing"))
    );
}

#[test]
fn a_dead_control_is_found_beside_a_field_that_loses_its_caret_to_it() {
    let mut h = Harness::new(Dead { beside_a_field: true }).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(80).blind_percent(0)).unwrap();
    let dead = |problem: &&Problem| problem.rule == Rule::DeadControl;
    let dead: Vec<_> = report
        .warnings()
        .filter(dead)
        .filter_map(|problem| problem.node.as_ref())
        .map(zelazo_ir::NodeKey::as_str)
        .collect();
    assert_eq!(dead, ["nothing"]);
}

/// A tree with room for more rows than it has: its middle is empty.
struct Short;

impl App for Short {
    type Msg = TreeInput;

    fn update(&mut self, _: TreeInput) -> Task<TreeInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TreeInput> {
        let rows = [TreeRow {
            id: "only".to_owned(),
            label: "The only one".to_owned(),
            depth: 0,
            has_children: false,
            expanded: false,
        }];
        let tree = tree_view(cx, "tree", "Tree", &rows).height(180.0).build(|input| input);
        column(cx, "root", Space::Md, [tree])
    }
}

#[test]
fn a_press_below_the_rows_of_a_tree_makes_it_no_dead_control() {
    let mut h = Harness::new(Short).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(60).blind_percent(0)).unwrap();
    let dead = report.warnings().find(|problem| problem.rule == Rule::DeadControl);
    assert!(dead.is_none(), "{}", report.summary());
    assert!(report.hits.values().sum::<u32>() > 10);
}

struct Glazed;

impl App for Glazed {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let glass = Element::container("glass")
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: Some(0.0),
                    top: Some(0.0),
                    right: Some(0.0),
                    bottom: Some(0.0),
                },
                ..LayoutStyle::default()
            })
            .on_pointer_down(|_| Msg::Press);
        let under = Element::container("under")
            .child(button(cx, "save", "Save").on_press(Msg::Press))
            .child(glass);
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "add", "Add").on_press(Msg::Press), under],
        )
    }
}

#[test]
fn a_control_something_always_lies_over_is_a_warning_that_names_what_does() {
    let mut h = Harness::new(Glazed).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(60).blind_percent(0)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    let unreachable: Vec<_> = report
        .warnings()
        .filter(|warning| warning.rule == Rule::UnreachableControl)
        .collect();
    let [warning] = unreachable.as_slice() else {
        panic!("one control is unreachable: {}", report.summary());
    };
    assert_eq!(warning.node.as_ref().map(zelazo_ir::NodeKey::as_str), Some("save"));
    assert!(warning.detail.contains("glass lies over it"), "{}", warning.detail);
}

/// A jog button that runs while it is held, and one that hears only where the pointer goes up.
#[derive(Default)]
struct Jog {
    held: u32,
    let_go: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Jogged {
    Held,
    LetGo,
}

impl App for Jog {
    type Msg = Jogged;

    fn update(&mut self, msg: Jogged) -> Task<Jogged> {
        match msg {
            Jogged::Held => self.held += 1,
            Jogged::LetGo => self.let_go += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Jogged> {
        let knob = |key: &str| {
            Element::new(key, Role::Button)
                .named(key)
                .child(label(&format!("{key}-text"), key))
        };
        let forward = knob("forward").on_hold(|_| Some(Jogged::Held));
        let back = knob("back").on_pointer_up(Jogged::LetGo);
        column(cx, "root", Space::Md, [forward, back])
    }
}

#[test]
fn a_button_that_only_hears_a_hold_or_a_release_is_held_too() {
    let mut h = Harness::new(Jog::default()).size(300, 200);
    let report = h.explore(&Explore::new(3).steps(60)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    assert_eq!(report.warnings().count(), 0, "{}", report.summary());
    assert!(
        h.app().held > 0 && h.app().let_go > 0,
        "{} holds, {} releases",
        h.app().held,
        h.app().let_go
    );
}
