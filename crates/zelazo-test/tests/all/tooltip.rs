//! Tooltips through the harness: shown while the pointer is over a control, in the tooltip layer, under it.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, Layer, LayoutStyle, Position, Size};
use zelazo_test::{DesignRules, Harness};
use zelazo_widgets::{button, column, label, with_rich_tooltip, with_tooltip};

struct Toolbar;

impl App for Toolbar {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        column(
            cx,
            "page",
            Space::Md,
            [
                with_tooltip(
                    cx,
                    "save",
                    button(cx, "save", "Save").on_press(()),
                    "Save the document (Ctrl+S)",
                ),
                label("under", "Text under the button"),
                button(cx, "other", "Other").on_press(()),
            ],
        )
    }
}

#[test]
fn a_tooltip_shows_under_its_control_after_the_pointer_rests_on_it_and_goes_away_after() {
    let mut h = Harness::new(Toolbar).size(400, 200);
    assert!(h.rect("save-tooltip").is_err(), "not without the pointer");
    let tree = h.tree().unwrap();
    let save = tree.nodes.iter().find(|n| n.key.as_str() == "save").unwrap();
    assert_eq!(save.name.as_deref(), Some("Save"));
    h.hover("save").unwrap();
    assert!(
        h.rect("save-tooltip").is_err(),
        "a pointer passing over shows nothing yet"
    );
    assert_eq!(
        h.runtime().next_timer_ms(),
        Some(500),
        "the view asked to be built again then"
    );
    h.advance(499);
    h.rect("save-tooltip").unwrap_err();
    h.advance(1);
    let tooltip = h.rect("save-tooltip").unwrap();
    let button = h.rect("save").unwrap();
    assert_eq!(tooltip.y, button.bottom() + 4.0, "under the button");
    assert_eq!(
        h.text("save-tooltip-text").as_deref(),
        Some("Save the document (Ctrl+S)")
    );
    let tree = h.tree().unwrap();
    let node = tree.nodes.iter().find(|n| n.key.as_str() == "save-tooltip").unwrap();
    assert_eq!(node.layer, Layer::Tooltip);
    h.assert_clean();
    h.hover("other").unwrap();
    assert!(h.rect("save-tooltip").is_err(), "gone when the pointer moved on");
}

/// Counts its builds: what tells whether moving between buttons builds the view again.
struct Switcher {
    tooltips: bool,
    builds: AtomicUsize,
}

impl App for Switcher {
    type Msg = bool;

    fn update(&mut self, tooltips: bool) -> Task<bool> {
        self.tooltips = tooltips;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<bool> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let first = button(cx, "first", "First").on_press(false);
        let first = if self.tooltips {
            with_tooltip(cx, "first", first, "Turns the tooltips off")
        } else {
            first
        };
        column(
            cx,
            "page",
            Space::Md,
            [first, button(cx, "second", "Second").on_press(true)],
        )
    }
}

#[test]
fn a_view_that_stopped_showing_tooltips_is_not_built_again_as_the_pointer_moves() {
    let mut h = Harness::new(Switcher {
        tooltips: true,
        builds: Default::default(),
    })
    .size(300, 200);
    h.runtime_mut().check_views(false);
    h.click("first").unwrap();
    assert!(!h.app().tooltips);
    let before = h.app().builds.load(Ordering::Relaxed);
    h.hover("second").unwrap();
    h.hover("first").unwrap();
    h.hover("second").unwrap();
    h.tree().unwrap();
    assert_eq!(
        h.app().builds.load(Ordering::Relaxed),
        before,
        "hover changes cost no build"
    );
}

#[test]
fn a_tooltip_shows_while_the_keyboard_has_its_control_and_not_after_a_click() {
    let mut h = Harness::new(Toolbar).size(400, 200);
    h.press_key(zelazo_app::Key::Tab, zelazo_app::Modifiers::NONE).unwrap();
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("save")
    );
    h.rect("save-tooltip").unwrap();
    h.press_key(zelazo_app::Key::Tab, zelazo_app::Modifiers::NONE).unwrap();
    assert!(h.rect("save-tooltip").is_err(), "gone with the focus");
    h.click("save").unwrap();
    assert!(
        h.rect("save-tooltip").is_err(),
        "a click focuses without the ring, and the pointer has not rested yet"
    );
}

#[test]
fn a_tooltip_at_the_bottom_of_the_window_shows_over_its_control() {
    struct Low;
    impl App for Low {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            let room = Element::container("room").layout(zelazo_ir::LayoutStyle {
                size: zelazo_ir::Size {
                    width: zelazo_ir::Dimension::Auto,
                    height: zelazo_ir::Dimension::Px(150.0),
                },
                shrink: 0.0,
                ..zelazo_ir::LayoutStyle::default()
            });
            column(
                cx,
                "page",
                Space::Md,
                [
                    room,
                    with_tooltip(cx, "save", button(cx, "save", "Save").on_press(()), "Save it"),
                ],
            )
        }
    }
    let mut h = Harness::new(Low).size(300, 200);
    h.hover("save").unwrap();
    h.advance(500);
    let (tooltip, save) = (h.rect("save-tooltip").unwrap(), h.rect("save").unwrap());
    assert_eq!(tooltip.bottom(), save.y - 4.0, "over the button: {tooltip:?} {save:?}");
    h.assert_clean();
}

#[test]
fn a_rich_tooltip_holds_a_view_built_only_while_it_shows() {
    struct Rich(AtomicUsize);
    impl App for Rich {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            let save = button(cx, "save", "Save").on_press(());
            let hint = || {
                self.0.fetch_add(1, Ordering::Relaxed);
                column(
                    cx,
                    "hint",
                    Space::Sm,
                    [label("one", "Save"), label("two", "to the disk")],
                )
            };
            Element::container("page").child(with_rich_tooltip(cx, "save", save, "Save to the disk", hint))
        }
    }
    let mut h = Harness::new(Rich(AtomicUsize::new(0))).size(300, 200);
    h.hover("save").unwrap();
    assert_eq!(h.app().0.load(Ordering::Relaxed), 0);
    h.advance(500);
    let (tooltip, second) = (h.rect("save-tooltip").unwrap(), h.rect("two").unwrap());
    assert!(
        second.bottom() <= tooltip.bottom() && second.y > tooltip.y,
        "{second:?} in {tooltip:?}"
    );
    let tree = h.tree().unwrap();
    let save = tree.nodes.iter().find(|n| n.key.as_str() == "save").unwrap();
    assert_eq!(save.description.as_deref(), Some("Save to the disk"));
    h.assert_clean();
}

/// Boxes whose place their parent decides, with a tooltip each or without.
struct Placed {
    tips: bool,
}

const PLACED: [&str; 5] = ["pinned", "stretched", "rest", "half", "last"];

impl App for Placed {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let boxed = |key: &'static str, layout: LayoutStyle| {
            let element = Element::container(key).layout(layout);
            if self.tips {
                with_tooltip(cx, key, element, "What it is")
            } else {
                element
            }
        };
        let pinned = |inset, size| LayoutStyle {
            position: Position::Absolute,
            inset,
            size,
            ..LayoutStyle::default()
        };
        let fixed = |width, height| Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        };
        let row = Element::container("row")
            .layout(LayoutStyle {
                size: fixed(300.0, 100.0),
                ..LayoutStyle::default()
            })
            .child(boxed(
                "pinned",
                pinned(
                    Edges {
                        left: Some(30.0),
                        bottom: Some(5.0),
                        ..Edges::default()
                    },
                    fixed(50.0, 20.0),
                ),
            ))
            .child(boxed(
                "stretched",
                pinned(
                    Edges {
                        top: Some(10.0),
                        right: Some(10.0),
                        bottom: Some(10.0),
                        left: Some(10.0),
                    },
                    Size::default(),
                ),
            ))
            .child(boxed(
                "half",
                LayoutStyle {
                    size: Size {
                        width: Dimension::Percent(50.0),
                        height: Dimension::Percent(50.0),
                    },
                    ..LayoutStyle::default()
                },
            ))
            .child(boxed(
                "last",
                LayoutStyle {
                    size: fixed(40.0, 10.0),
                    shrink: 0.0,
                    align_self: Some(Align::End),
                    ..LayoutStyle::default()
                },
            ));
        let rest = LayoutStyle {
            grow: 1.0,
            basis: Dimension::Px(0.0),
            min_size: fixed(0.0, 0.0),
            ..LayoutStyle::default()
        };
        let column = Element::container("column")
            .layout(LayoutStyle {
                size: fixed(300.0, 80.0),
                ..LayoutStyle::default()
            })
            .child(boxed("rest", rest));
        Element::container("page").child(row).child(column)
    }
}

#[test]
fn a_tooltip_leaves_its_element_where_it_is_without_one() {
    let rects = |tips| {
        let mut h = Harness::new(Placed { tips }).size(400, 300);
        PLACED.map(|key| (key, h.rect(key).unwrap()))
    };
    assert_eq!(rects(true), rects(false));
}

struct LongHint;

impl App for LongHint {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let path = "/home/someone/".to_owned() + &"a folder with a long name/".repeat(8) + &"unbroken".repeat(12);
        column(
            cx,
            "page",
            Space::Md,
            [with_tooltip(cx, "file", label("file", "file"), path)],
        )
    }
}

#[test]
fn a_long_hint_wraps_and_stays_in_the_window() {
    for width in [1000, 240] {
        let mut h = Harness::new(LongHint).size(width, 400);
        h.hover("file").unwrap();
        h.advance(500);
        let hint = h.rect("file-tooltip").unwrap();
        let text = h.rect("file-tooltip-text").unwrap();
        assert!(hint.x >= 0.0 && hint.x + hint.width <= width as f32, "{hint:?}");
        assert!(
            text.height > 30.0 && text.bottom() <= hint.bottom(),
            "{text:?} in {hint:?}"
        );
        let lints = h.design_lints(&DesignRules::desktop()).unwrap();
        assert_eq!(lints, []);
        h.assert_clean();
    }
}
