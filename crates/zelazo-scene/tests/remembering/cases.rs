use std::collections::BTreeMap;
use std::sync::Arc;

use zelazo_ir::{
    Dimension, Display, EventKind, FlexDirection, Interaction, Layer, LayoutStyle, Node, NodeKey, Overflow, Role,
    Shown, Size, State, Style, TreeChanges,
};
use zelazo_layout::{EstimateMeasure, Layout, LayoutMemory, layout_window_remembering};
use zelazo_scene::{NoInk, SceneMemory, build_scene_with};
use zelazo_theme::Theme;

use crate::*;

#[test]
fn a_frame_that_changes_one_text_shares_every_other_command_with_the_last_list() {
    let page = |title: &str| {
        Node::container("root").with_children(std::iter::once(Node::text("title", title)).chain((0..50).map(|index| {
            Node::container(format!("card-{index}"))
                .style(Style {
                    fill: Some("color.surface".into()),
                    ..Style::default()
                })
                .child(Node::text(format!("label-{index}"), format!("row {index}")))
        })))
    };
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    let idle = Interaction::default();
    let scroll = BTreeMap::new();
    drop(frames.frame(page("frame 1"), &theme, &idle, &scroll, "first"));
    drop(frames.frame(page("frame 2"), &theme, &idle, &scroll, "second"));
    assert_eq!(frames.shared, 100, "all but the title");
    drop(frames.frame(page("frame 2"), &theme, &idle, &scroll, "third"));
    assert_eq!(frames.shared, 201);
}

#[test]
fn rows_scrolled_out_of_sight_and_back_are_painted_like_from_scratch() {
    // Rows, some with a motion of their own, in a list taller than its box, scrolled down past them and back; some
    // hidden for a while, out of sight or not.
    let page = |hidden: bool| {
        let rows = (0..40).map(|index| {
            let mut row = Node::container(format!("row-{index}"))
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(180.0),
                        height: Dimension::Px(24.0),
                    },
                    shrink: 0.0,
                    display: if hidden && index % 7 == 2 {
                        Display::Hidden
                    } else {
                        Display::default()
                    },
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some(
                        if index % 3 == 0 {
                            "color.accent"
                        } else {
                            "color.surface"
                        }
                        .into(),
                    ),
                    ..Style::default()
                })
                .child(Node::text(format!("label-{index}"), format!("row {index}")));
            if index % 4 == 1 {
                row.style.effects.motion = Some("motion.quick".into());
            }
            row
        });
        let list = Node::container("list")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(120.0),
                },
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .with_children(rows);
        Node::container("root").child(list)
    };
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    let idle = Interaction::default();
    let offsets = (0..30).map(|step| step * 23).chain((0..30).rev().map(|step| step * 31));
    for (step, offset) in offsets.enumerate() {
        let scroll = BTreeMap::from([(NodeKey::new("list"), (0.0, f64::from(offset)))]);
        let hidden = (step / 9) % 2 == 1;
        drop(frames.frame(page(hidden), &theme, &idle, &scroll, &format!("step {step}")));
    }
}

#[test]
fn a_part_stops_showing_the_press_of_a_control_that_took_another_key() {
    let page = |control: &str| {
        let mut button = Node::container(control).child(
            Node::container("track")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(40.0),
                        height: Dimension::Px(20.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(
                    Style {
                        fill: Some("color.accent".into()),
                        ..Style::default()
                    }
                    .part(),
                ),
        );
        button.listens.insert(EventKind::Press);
        Node::container("root").child(button)
    };
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    let pressed = Interaction {
        pressed: Some(NodeKey::new("switch")),
        ..Interaction::default()
    };
    let scroll = BTreeMap::new();
    drop(frames.frame(page("switch"), &theme, &pressed, &scroll, "pressed"));
    drop(frames.frame(page("toggle"), &theme, &pressed, &scroll, "renamed"));
}

#[test]
fn a_layout_of_another_tree_is_reported_like_from_scratch_and_nothing_is_kept_from_it() {
    let tree = |key: &str| Node::container("root").child(Node::text(key, "text"));
    let theme = Arc::new(Theme::dark());
    let idle = Interaction::default();
    let scroll = BTreeMap::new();
    let viewport = Size {
        width: 200.0,
        height: 100.0,
    };
    let measure = EstimateMeasure::default();
    let lay_out = |root: &Node| {
        let (all, mut memory) = (TreeChanges::All, LayoutMemory::default());
        layout_window_remembering(root, viewport, &measure, &scroll, 0, &all, &mut memory)
    };
    let mut memory = SceneMemory::default();
    let every = |_: &Layout| &TreeChanges::All;
    let layout = lay_out(&tree("a"));
    same(
        &build_scene_with(&tree("a"), &layout, &theme, &idle),
        &memory.build(&tree("a"), &layout, (&theme, &NoInk), &idle, (every(&layout), None)),
        "first",
    );
    let other = lay_out(&tree("b"));
    let mismatched = memory.build(&tree("a"), &other, (&theme, &NoInk), &idle, (every(&other), None));
    same(
        &build_scene_with(&tree("a"), &other, &theme, &idle),
        &mismatched,
        "another tree",
    );
    assert_eq!(mismatched.diagnostics.len(), 1);
    same(
        &build_scene_with(&tree("b"), &other, &theme, &idle),
        &memory.build(&tree("b"), &other, (&theme, &NoInk), &idle, (every(&other), None)),
        "after the mismatch",
    );
}

#[test]
fn what_only_shows_under_the_pointer_or_in_a_shade_is_still_seen_to_change() {
    let page = |disabled: bool, listens: bool, vertical: bool| {
        let mut button = Node::new("button", Role::Button)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.accent".into()),
                ..Style::default()
            })
            .state(State {
                disabled,
                ..State::default()
            });
        if listens {
            button.listens.insert(EventKind::Press);
        }
        let mut shade = Node::gradient("shade", "color.accent", "color.surface", vertical);
        shade.layout.size = Size {
            width: Dimension::Px(60.0),
            height: Dimension::Px(20.0),
        };
        Node::container("root").with_children([button, shade])
    };
    let theme = Arc::new(Theme::dark());
    let hovered = Interaction {
        hover: Some(NodeKey::new("button")),
        ..Interaction::default()
    };
    let scroll = BTreeMap::new();
    let mut frames = Frames::new();
    let steps = [
        (false, true, false),
        (true, true, false),
        (false, true, false),
        (false, false, false),
        (false, false, true),
        (false, true, true),
    ];
    for (step, (disabled, listens, vertical)) in steps.into_iter().enumerate() {
        let root = page(disabled, listens, vertical);
        drop(frames.frame(root, &theme, &hovered, &scroll, &format!("step {step}")));
    }
}

#[test]
fn a_part_of_a_control_is_painted_again_when_the_control_it_belongs_to_changes_state_or_is_another() {
    #[derive(Clone, Copy, Default)]
    struct Page {
        disabled: bool,
        listens: bool,
        shown: Option<Shown>,
        /// The box between the control and its part hears the pointer itself.
        inner_listens: bool,
        /// The part is posed itself, which shows while nothing above it has a state.
        part_shown: bool,
    }
    let sized = |node: Node| {
        node.layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(40.0),
                height: Dimension::Px(20.0),
            },
            ..LayoutStyle::default()
        })
    };
    let page = |page: Page| {
        let mut part = sized(Node::container("mark")).style(
            Style {
                fill: Some("color.accent".into()),
                ..Style::default()
            }
            .part(),
        );
        if page.part_shown {
            part.style = part.style.shown_as(Shown::Hovered);
        }
        let mut inner = Node::container("inner").with_children([part]);
        if page.inner_listens {
            inner.listens.insert(EventKind::Press);
        }
        let mut control = Node::new("control", Role::Checkbox)
            .state(State {
                disabled: page.disabled,
                ..State::default()
            })
            .with_children([inner]);
        if page.listens {
            control.listens.insert(EventKind::Press);
        }
        if let Some(shown) = page.shown {
            control.style = control.style.shown_as(shown);
        }
        Node::container("root").with_children([control, sized(Node::container("other"))])
    };
    let theme = Arc::new(Theme::dark());
    let (none, scroll) = (Interaction::default(), BTreeMap::new());
    let over = |key: &str| Interaction {
        hover: Some(NodeKey::new(key)),
        ..Interaction::default()
    };
    let held = Interaction {
        pressed: Some(NodeKey::new("control")),
        ..over("control")
    };
    let listening = Page {
        listens: true,
        ..Page::default()
    };
    let steps = [
        (listening, &none),
        (listening, &over("control")),
        (listening, &held),
        (listening, &over("other")),
        (listening, &over("control")),
        (
            Page {
                disabled: true,
                ..listening
            },
            &over("control"),
        ),
        (listening, &over("control")),
        (Page::default(), &over("control")),
        (
            Page {
                shown: Some(Shown::Pressed),
                ..Page::default()
            },
            &none,
        ),
        (
            Page {
                shown: Some(Shown::Hovered),
                ..Page::default()
            },
            &none,
        ),
        (listening, &over("control")),
        (
            Page {
                inner_listens: true,
                ..listening
            },
            &over("control"),
        ),
        (listening, &over("control")),
        (
            Page {
                part_shown: true,
                ..Page::default()
            },
            &none,
        ),
        (
            Page {
                part_shown: true,
                disabled: true,
                shown: Some(Shown::Pressed),
                ..Page::default()
            },
            &none,
        ),
    ];
    let mut frames = Frames::new();
    for (step, (state, interaction)) in steps.into_iter().enumerate() {
        drop(frames.frame(page(state), &theme, interaction, &scroll, &format!("step {step}")));
    }
}

#[test]
fn a_moving_node_that_takes_the_place_of_one_painted_later_keeps_its_motion() {
    let moving = |key: &str, popup: bool| {
        let mut node = Node::container(key)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(40.0),
                    height: Dimension::Px(20.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.accent".into()),
                ..Style::default()
            });
        node.style.effects.motion = Some("motion.quick".into());
        if popup {
            node.layer = Layer::Popup;
        }
        node
    };
    let theme = Arc::new(Theme::dark());
    let (none, scroll) = (Interaction::default(), BTreeMap::new());
    let mut frames = Frames::new();
    // The popup is painted last though it comes first in the tree: in the second frame its place still remembers
    // the key that the place painted before it has now.
    let first = Node::container("root").with_children([moving("kept", true), moving("gone", false)]);
    let second = Node::container("root").with_children([moving("new", true), moving("kept", false)]);
    drop(frames.frame(first, &theme, &none, &scroll, "first"));
    drop(frames.frame(second, &theme, &none, &scroll, "keys moved"));
}

#[test]
fn a_node_moved_under_another_parent_inherits_from_it_though_the_tree_has_as_many_nodes() {
    let colored = |key: &str, token: &str| {
        Node::container(key).style(Style {
            foreground: Some(token.into()),
            ..Style::default()
        })
    };
    let text = || Node::text("text", "inherits");
    let beside = colored("root", "color.accent").with_children([colored("wrap", "color.on_surface"), text()]);
    let inside = colored("root", "color.accent").child(colored("wrap", "color.on_surface").child(text()));
    let theme = Arc::new(Theme::dark());
    let idle = Interaction::default();
    let scroll = BTreeMap::new();
    let mut frames = Frames::new();
    drop(frames.frame(beside.clone(), &theme, &idle, &scroll, "beside"));
    drop(frames.frame(inside, &theme, &idle, &scroll, "inside"));
    drop(frames.frame(beside, &theme, &idle, &scroll, "beside again"));
}
