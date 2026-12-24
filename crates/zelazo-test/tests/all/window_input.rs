//! What a window needs from the harness: frames that repaint only the damage, a size that changes while the
//! application runs, presses that carry their click count, and a wheel that finds what to scroll.

use zelazo_app::{App, Element, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, Style};
use zelazo_test::{DamageKind, Harness, Raster};
use zelazo_widgets::button;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Count,
    Open,
}

#[derive(Default)]
struct Page {
    count: u32,
    opened: u32,
}

fn scroll_box(key: &str, height: f32, children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
    Element::new(key, Role::ScrollView)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(height),
            },
            overflow_y: Overflow::Scroll,
            direction: FlexDirection::Column,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(children)
}

fn line(key: String, height: f32) -> Element<Msg> {
    Element::text(key.clone(), key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Auto,
            height: Dimension::Px(height),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Count => self.count += 1,
            Msg::Open => self.opened += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let inner = scroll_box("inner", 60.0, (0..5).map(|i| line(format!("inner{i}"), 20.0)));
        let outer = scroll_box(
            "outer",
            120.0,
            [inner]
                .into_iter()
                .chain((0..6).map(|i| line(format!("outer{i}"), 20.0))),
        );
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(10.0),
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.background".into()),
                ..Style::default()
            })
            .child(
                button(cx, "count", format!("Count {}", self.count))
                    .on_press(Msg::Count)
                    .on_double_press(Msg::Open),
            )
            .child(outer)
    }
}

fn page() -> Harness<Page> {
    Harness::new(Page::default()).size(300, 240)
}

fn offset(h: &Harness<Page>, key: &str) -> f64 {
    h.runtime()
        .ui()
        .scroll
        .iter()
        .find(|(name, _)| name.as_str() == key)
        .map_or(0.0, |(_, offset)| offset.y)
}

#[test]
fn incremental_frames_are_the_same_pixels_as_checked_full_frames() {
    let (mut window, mut reference) = (page().incremental(), page());
    assert_eq!(window.take_damage().unwrap().0, DamageKind::Initial);
    let mut step = |act: &dyn Fn(&mut Harness<Page>)| {
        act(&mut window);
        act(&mut reference);
        assert_eq!(window.frame().unwrap(), reference.frame().unwrap());
        reference.assert_clean();
        window.assert_clean();
    };
    step(&|h| h.hover("count").unwrap());
    step(&|h| {
        h.click("count").unwrap();
    });
    step(&|h| {
        h.scroll_at(50.0, 100.0, 0.0, 30.0).unwrap();
    });
    step(&|h| h.pointer_leave());
    step(&|h| h.set_theme(zelazo_theme::Theme::light()));
    step(&|h| h.resize(260, 200));
}

#[test]
fn damage_adds_up_over_the_frames_rendered_since_it_was_taken() {
    let mut h = page().incremental();
    assert_eq!(h.take_damage().unwrap().0, DamageKind::Initial);
    assert!(!h.needs_frame());
    assert_eq!(h.take_damage().unwrap(), (DamageKind::None, Vec::new()));
    h.hover("count").unwrap();
    assert!(h.needs_frame());
    h.tree().unwrap();
    h.hover("count").unwrap();
    h.tree().unwrap();
    let (kind, regions) = h.take_damage().unwrap();
    assert_eq!(
        kind,
        DamageKind::Regions,
        "a frame rendered for `tree` does not swallow the change"
    );
    let button = h.rect("count").unwrap();
    assert!(
        regions
            .iter()
            .all(|r| r.x >= button.x - 4.0 && r.right() <= button.right() + 4.0),
        "{regions:?}"
    );
    h.hover("count").unwrap();
    assert_eq!(h.take_damage().unwrap().0, DamageKind::None);
    h.hover("count").unwrap();
    h.set_theme(zelazo_theme::Theme::light());
    h.frame().unwrap();
    h.pointer_leave();
    assert_eq!(
        h.take_damage().unwrap().0,
        DamageKind::Full,
        "a full repaint stays full"
    );
}

#[test]
fn frames_painted_on_demand_cost_no_raster_until_the_pixels_are_asked_for() {
    let (mut lazy, mut reference) = (page(), page());
    lazy.set_raster(Raster::OnDemand);
    lazy.click("count").unwrap();
    reference.click("count").unwrap();
    let stats = lazy.stats().unwrap();
    assert_eq!(
        (stats.drawn, stats.glyphs),
        (0, 0),
        "nothing was painted for the layout and the tree"
    );
    assert!(lazy.display_list().unwrap().0.commands.len() > 3);
    assert_eq!(lazy.take_damage().unwrap().0, DamageKind::Initial);
    assert_eq!(lazy.frame().unwrap(), reference.frame().unwrap());
    lazy.pointer_leave();
    reference.pointer_leave();
    assert_eq!(lazy.take_damage().unwrap().0, DamageKind::Regions);
    assert_eq!(
        lazy.frame().unwrap(),
        reference.frame().unwrap(),
        "painted again after a change"
    );
    lazy.assert_clean();
}

#[test]
fn resizing_a_running_application_lays_it_out_again_and_paints_from_scratch() {
    let mut h = page().incremental();
    h.click("count").unwrap();
    h.take_damage().unwrap();
    h.resize(500, 400);
    assert_eq!(h.window(), (500, 400));
    assert_eq!(h.take_damage().unwrap().0, DamageKind::Initial);
    assert_eq!((h.frame().unwrap().width(), h.frame().unwrap().height()), (500, 400));
    assert_eq!(h.app().count, 1, "the state stays");
    let frames = h.frames_rendered();
    h.resize(500, 400);
    h.frame().unwrap();
    assert_eq!(h.frames_rendered(), frames, "the same size is not a change");
}

#[test]
fn the_second_press_in_a_row_is_a_double_press_and_the_third_a_click_again() {
    let mut h = page();
    for clicks in 1..=3 {
        h.press_at("count", Modifiers::NONE, clicks).unwrap();
        h.release("count").unwrap();
    }
    assert_eq!((h.app().count, h.app().opened), (2, 1));
    h.press_at("count", Modifiers::NONE, 2).unwrap();
    assert_eq!(h.release("outer0").unwrap(), None, "released elsewhere");
    assert_eq!((h.app().count, h.app().opened), (2, 1));
}

#[test]
fn the_wheel_scrolls_the_innermost_node_that_can_still_move() {
    let mut h = page();
    let inner = h.rect("inner").unwrap().center();
    let moved = h.scroll_at(inner.x, inner.y, 0.0, 30.0).unwrap();
    assert_eq!(moved.as_ref().map(zelazo_ir::NodeKey::as_str), Some("inner"));
    assert_eq!((offset(&h, "inner"), offset(&h, "outer")), (30.0, 0.0));
    h.scroll_at(inner.x, inner.y, 0.0, 30.0).unwrap();
    assert_eq!(
        offset(&h, "inner"),
        40.0,
        "five 20px lines in 60px scroll by 40 at most"
    );
    h.advance(500);
    let moved = h.scroll_at(inner.x, inner.y, 0.0, 30.0).unwrap();
    assert_eq!(
        moved.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("outer"),
        "at its end the next wheel goes on"
    );
    assert_eq!((offset(&h, "inner"), offset(&h, "outer")), (40.0, 30.0));
    assert_eq!(h.scroll_at(5.0, 5.0, 0.0, 30.0).unwrap(), None, "nothing scrolls there");
    assert!(h.scroll_at(inner.x, inner.y, 0.0, -1000.0).unwrap().is_some());
    h.assert_clean();
}

#[test]
fn a_display_scale_keeps_the_layout_and_paints_it_with_more_pixels() {
    let (mut plain, mut dense) = (page(), Harness::new(Page::default()).size(600, 480).scale(2.0));
    let button = plain.rect("count").unwrap();
    assert_eq!(dense.rect("count").unwrap(), button, "rects stay in units of layout");
    let frame = dense.frame().unwrap().clone();
    assert_eq!((frame.width(), frame.height()), (600, 480));
    let (x, y) = ((button.x + 3.0) as u32, button.center().y as u32);
    assert_eq!(
        frame.pixel(2 * x, 2 * y),
        plain.frame().unwrap().pixel(x, y),
        "the button fill is where it was, twice as far from the corner"
    );
    let tree = dense.tree().unwrap();
    assert_eq!((tree.window.width, tree.window.scale), (600, 2.0));
    assert!(dense.tree_json().unwrap().contains("\"scale\": 2.0"));
    assert!(!plain.tree_json().unwrap().contains("\"scale\""), "left out at 1");

    dense.take_damage().unwrap();
    let centre = button.center();
    dense.click((centre.x, centre.y)).unwrap();
    assert_eq!(dense.app().count, 1, "points given to input are in units of layout");
    let (kind, regions) = dense.take_damage().unwrap();
    assert_eq!(kind, DamageKind::Regions);
    assert!(
        regions
            .iter()
            .all(|r| r.x >= 2.0 * button.x - 8.0 && r.right() <= 2.0 * button.right() + 8.0),
        "damage is in pixels: {regions:?}"
    );
    dense.assert_clean();

    dense.set_scale(1.0);
    assert_eq!(dense.take_damage().unwrap().0, DamageKind::Initial);
    assert_eq!(
        dense.frame().unwrap().width(),
        600,
        "the window keeps its pixels and shows more"
    );
    assert_eq!(dense.app().count, 1);
}

/// "Open" at the place of a node that hears a double click once it was pressed.
#[derive(Default)]
struct Opens {
    open: bool,
    presses: Vec<u8>,
    clicks: u32,
    double: u32,
}

#[derive(Clone, Debug)]
enum OpensMsg {
    Open,
    Down(u8),
    Click,
    Double,
}

impl App for Opens {
    type Msg = OpensMsg;

    fn update(&mut self, msg: OpensMsg) -> Task<OpensMsg> {
        match msg {
            OpensMsg::Open => self.open = true,
            OpensMsg::Down(number) => self.presses.push(number),
            OpensMsg::Click => self.clicks += 1,
            OpensMsg::Double => self.double += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<OpensMsg> {
        if !self.open {
            return button(cx, "open", "Open").on_press(OpensMsg::Open);
        }
        button(cx, "file", "File")
            .on_press(OpensMsg::Click)
            .on_double_press(OpensMsg::Double)
            .on_pointer_down(|press| OpensMsg::Down(press.clicks))
    }
}

#[test]
fn quick_presses_on_what_the_first_one_brought_start_over_there() {
    let mut h = Harness::new(Opens::default()).size(200, 100);
    let at = h.rect("open").unwrap().center();
    for clicks in 1..=3 {
        h.press_at((at.x, at.y), Modifiers::NONE, clicks).unwrap();
        h.release((at.x, at.y)).unwrap();
    }
    let Opens {
        presses,
        clicks,
        double,
        ..
    } = h.app();
    assert_eq!((presses.as_slice(), *clicks, *double), ([1, 2].as_slice(), 1, 1));
}
