//! What fits only at the text size, in the window and in the language a screen was made in.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Role, Size};
use zelazo_test::{DesignRules, Explore, FitCase, Harness, Rule, TreeDump, Unfit};
use zelazo_widgets::{column, label, row};

struct Page {
    boxed: bool,
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let sized = |width: f32, height: Dimension| LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height,
            },
            shrink: 0.0,
            overflow_x: if self.boxed { Overflow::Clip } else { Overflow::Visible },
            overflow_y: if self.boxed { Overflow::Clip } else { Overflow::Visible },
            ..LayoutStyle::default()
        };
        let boxed = |key: &str, width, height, words: &str| {
            Element::container(format!("{key}-box"))
                .layout(sized(
                    width,
                    if self.boxed {
                        Dimension::Px(height)
                    } else {
                        Dimension::Auto
                    },
                ))
                .child(label(key, words))
        };
        let buttons = (0..4).map(|at| {
            Element::new(format!("tool-{at}"), Role::Button)
                .named("Tool")
                .on_press(())
                .layout(sized(90.0, Dimension::Px(30.0)))
        });
        let tools = row(cx, "tools", Space::Sm, buttons).map_node(|mut node| {
            node.layout.wrap = !self.boxed;
            node
        });
        let rows = (0..40).map(|at| label(&format!("line-{at}"), "A line"));
        let list = column(cx, "list", Space::Sm, rows).map_node(|mut node| {
            node.layout.overflow_y = Overflow::Scroll;
            node.layout.size.height = Dimension::Px(100.0);
            node
        });
        column(
            cx,
            "root",
            Space::Md,
            [
                boxed("wide", 300.0, 20.0, "Remember this folder"),
                boxed("tight", 150.0, 20.0, "Remember this folder"),
                boxed("short", if self.boxed { 34.0 } else { 60.0 }, 30.0, "Yes"),
                tools,
                list,
            ],
        )
    }
}

fn page(boxed: bool) -> Harness<Page> {
    Harness::new(Page { boxed }).size(400, 300)
}

fn told(found: &[Unfit]) -> Vec<(FitCase, &str)> {
    found.iter().map(|found| (found.case, found.group.lint.key())).collect()
}

#[test]
fn what_fits_only_as_it_was_made_is_told_with_the_mildest_case_that_breaks_it() {
    let mut h = page(true);
    assert_eq!(h.design_lints(&DesignRules::desktop()).unwrap(), []);
    let found = h.unfit(&DesignRules::desktop()).unwrap();
    assert_eq!(
        told(&found),
        [
            (FitCase::TextScale { scale: 1.25 }, "tight"),
            (FitCase::TextScale { scale: 1.5 }, "wide"),
            (
                FitCase::Window {
                    width: 320.0,
                    height: 300.0
                },
                "tool-3"
            ),
            (FitCase::LongerTexts, "short"),
        ],
        "{found:#?}"
    );
    let grows: Vec<bool> = found
        .iter()
        .map(|found| found.to_string().contains("cx.line_box(height)"))
        .collect();
    assert_eq!(grows, [true, true, false, false], "{found:#?}");
}

#[test]
fn a_screen_whose_boxes_grow_and_wrap_has_nothing_to_tell() {
    let found = page(false).unfit(&DesignRules::desktop()).unwrap();
    assert_eq!(found, [], "{found:#?}");
}

/// Without what the last frame painted again.
fn tree_of(h: &mut Harness<Page>) -> TreeDump {
    let mut tree = h.tree().expect("the tree");
    for node in &mut tree.nodes {
        node.repainted = false;
    }
    tree
}

#[test]
fn the_screen_is_put_back_as_it_was() {
    let mut h = page(true);
    h.scroll("list", 0.0, 120.0).unwrap();
    h.focus("tool-1").unwrap();
    h.take_slow_frames();
    let (tree, png) = (tree_of(&mut h), h.png().unwrap());
    let frames = h.slow_frames().frames;
    h.unfit(&DesignRules::desktop()).unwrap();
    assert_eq!(h.slow_frames().frames, frames, "frames nobody saw are not counted");
    assert!(tree_of(&mut h) == tree, "the tree is the same");
    assert!(h.png().unwrap() == png, "the picture is the same");
}

#[test]
fn the_explorer_tries_the_other_sizes_on_every_new_screen_when_asked() {
    let explored = |plan: Explore| {
        let mut h = Harness::new(Page { boxed: true }).size(400, 300);
        let before = h.tree().expect("drawn");
        let report = h
            .explore(&plan.steps(6).blind_percent(0).keep_going())
            .expect("explored");
        assert_eq!(h.tree().expect("drawn").window, before.window);
        let cases = report.warnings().filter(|warning| warning.rule == Rule::Design);
        cases.map(|warning| warning.detail.clone()).collect::<Vec<_>>()
    };
    assert_eq!(explored(Explore::new(1)), [""; 0]);
    let found = explored(Explore::new(1).fit());
    assert!(
        found.iter().any(|found| found.starts_with("with a text scale of")),
        "{found:?}"
    );
}

struct Bar;

impl App for Bar {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let layout = LayoutStyle {
            size: Size {
                width: Dimension::Px(300.0),
                height: Dimension::Px(22.0),
            },
            ..LayoutStyle::default()
        };
        let bar = Element::container("bar").layout(layout).child(label("status", "Ready"));
        Element::container("root").child(bar)
    }
}

#[test]
fn what_grows_out_of_a_box_of_a_fixed_height_with_the_text_is_told() {
    let mut h = Harness::new(Bar).size(400, 300);
    h.assert_clean();
    let found = h.unfit(&DesignRules::desktop()).unwrap();
    assert_eq!(
        told(&found),
        [(FitCase::TextScale { scale: 1.25 }, "status")],
        "{found:#?}"
    );
    assert!(found[0].to_string().contains("cx.line_box(height)"), "{}", found[0]);
}
