//! `Style::backdrop_blur`: a panel shows what lies under it blurred, and a change under its reach repaints it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size, Style};
use zelazo_scene::Op;
use zelazo_test::{DamageKind, Harness};

struct Frosted {
    /// Where the red box under the panel's reach stands.
    left: f32,
}

fn at<Msg>(element: Element<Msg>, (left, top): (f32, f32), (width, height): (f32, f32)) -> Element<Msg> {
    element.layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(left),
            top: Some(top),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    })
}

impl App for Frosted {
    type Msg = f32;

    fn update(&mut self, left: f32) -> Task<f32> {
        self.left = left;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let filled = |color: &str| Style {
            fill: Some(color.into()),
            ..Style::default()
        };
        let red = at(Element::container("red"), (self.left, 40.0), (20.0, 20.0)).style(filled("#ff0000"));
        let panel = at(Element::container("panel"), (60.0, 20.0), (100.0, 60.0)).style(
            Style {
                fill: Some("#ffffff30".into()),
                radius: Some("radius.lg".into()),
                ..Style::default()
            }
            .backdrop_blur(6.0),
        );
        Element::container("root").child(red).child(panel)
    }
}

#[test]
fn a_panel_blurs_what_lies_under_it_and_repaints_when_that_changes_within_its_reach() {
    let mut h = Harness::new(Frosted { left: 10.0 }).size(240, 120);
    let (list, _) = h.display_list().unwrap();
    let backdrop = list
        .commands
        .iter()
        .find(|command| matches!(command.op, Op::Backdrop { .. }));
    assert!(backdrop.is_some_and(|command| command.key.as_str() == "panel"));
    h.take_damage().unwrap();
    // Right up to the panel's left edge: outside its box, inside the reach of a blur of 6.
    h.send(40.0);
    let (kind, regions) = h.take_damage().unwrap();
    assert_eq!(kind, DamageKind::Regions);
    let panel = h.rect("panel").unwrap();
    assert!(
        regions.iter().any(|region| region.intersect(panel) == Some(panel)),
        "the whole panel is repainted: {regions:?}"
    );
    let frame = h.frame().unwrap();
    let [red, green, ..] = frame.pixel(62, 50).unwrap();
    assert!(red > green + 20, "the red box shows through blurred: {red} {green}");
    h.send(100.0);
    h.frame().unwrap();
    h.assert_clean();
}

struct Toast {
    shown: bool,
}

impl App for Toast {
    type Msg = bool;

    fn update(&mut self, shown: bool) -> Task<bool> {
        self.shown = shown;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let mut style = Style {
            fill: Some("#ffffff30".into()),
            ..Style::default()
        }
        .backdrop_blur(4.0);
        style.effects.motion = Some("motion.quick".into());
        let toast = at(Element::container("toast"), (20.0, 20.0), (100.0, 40.0)).style(style);
        let root = Element::container("root");
        if self.shown { root.child(toast) } else { root }
    }
}

fn backdrop_alpha(h: &mut Harness<Toast>) -> Option<u8> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands.iter().find_map(|command| match command.op {
        Op::Backdrop { tint, .. } => Some(tint.a),
        _ => None,
    })
}

#[test]
fn a_panel_that_appears_fades_its_blur_in_with_its_fill() {
    let mut h = Harness::new(Toast { shown: false }).size(200, 100);
    h.frame().unwrap();
    h.send(true);
    let first = backdrop_alpha(&mut h).unwrap();
    h.clock().advance(60);
    let between = backdrop_alpha(&mut h).unwrap();
    assert!(first < between && between < 255, "fading in: {first} then {between}");
    h.clock().advance(200);
    assert_eq!(backdrop_alpha(&mut h), Some(255));
    h.assert_clean();
}
