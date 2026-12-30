//! The debug overlay outlines what a user cannot read or reach.

use std::time::Duration;

use web_time::Instant;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Role, Size};
use zelazo_layout::Rect;
use zelazo_protocol::Server;
use zelazo_scene::{DisplayList, Op};
use zelazo_shell::Session;
use zelazo_test::Harness;

struct Rows {
    left: f32,
}

impl App for Rows {
    type Msg = f32;

    fn update(&mut self, left: f32) -> Task<f32> {
        self.left = left;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        Element::container("root").with_children((0..2).map(|row| {
            Element::new(format!("row-{row}-delete"), Role::Button)
                .named("Delete")
                .on_press(0.0)
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        left: Some(self.left),
                        top: Some(100.0 + 40.0 * row as f32),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(30.0),
                        height: Dimension::Px(30.0),
                    },
                    ..LayoutStyle::default()
                })
        }))
    }
}

fn marks(overlay: &DisplayList) -> Vec<Rect> {
    let frames = overlay.commands.iter().filter(|command| {
        command.key.as_str().starts_with("overlay.lint.") && command.key.as_str().ends_with(".frame")
    });
    frames.map(|command| command.op.rect()).collect()
}

fn texts(overlay: &DisplayList) -> Vec<&str> {
    let texts = overlay.commands.iter().filter_map(|command| match &command.op {
        Op::Text { text, .. } => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn the_overlay_marks_controls_out_of_the_window_at_its_edge_until_they_are_back() {
    let mut session = Session::new(Server::new(Harness::new(Rows { left: 400.0 }).size(300, 300)));
    session.set_debug_overlay(true);
    let now = Instant::now();
    assert!(
        marks(&session.paint().unwrap().overlay.unwrap()).is_empty(),
        "not looked yet"
    );
    assert!(session.look_for_faults(now).unwrap(), "something new to show");
    assert!(
        !session.look_for_faults(now + Duration::from_secs(3)).unwrap(),
        "the same"
    );
    let overlay = session.paint().unwrap().overlay.unwrap();
    let edge = |y| Rect::new(292.0, y, 8.0, 30.0);
    assert_eq!(marks(&overlay), [edge(100.0), edge(140.0)]);
    let texts = texts(&overlay);
    assert_eq!(
        texts.iter().filter(|text| **text == "out of reach").count(),
        1,
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("the control row-0-delete cannot be brought into sight")),
        "{texts:?}"
    );

    session.harness_mut().send(20.0);
    session.paint().unwrap();
    assert!(session.look_for_faults(now).unwrap());
    assert!(marks(&session.paint().unwrap().overlay.unwrap()).is_empty());
}

#[test]
fn the_panel_stands_where_it_hides_no_outline() {
    let size = (1000, 700);
    let mut session = Session::new(Server::new(Harness::new(Rows { left: 1100.0 }).size(size.0, size.1)));
    session.set_debug_overlay(true);
    let panel = |session: &mut Session<Rows>| {
        let overlay = session.paint().unwrap().overlay.unwrap();
        let panel = overlay
            .commands
            .iter()
            .find(|command| command.key.as_str() == "overlay.panel");
        let told = overlay
            .commands
            .iter()
            .filter(|command| command.key.as_str().starts_with("overlay.lint."));
        (
            panel.unwrap().op.rect(),
            told.map(|command| command.op.rect()).collect::<Vec<_>>(),
        )
    };
    let (before, _) = panel(&mut session);
    assert_eq!((before.right(), before.y), (992.0, 8.0));
    session.look_for_faults(Instant::now()).unwrap();
    let (after, told) = panel(&mut session);
    assert!(told.len() > 2, "the frames and a label: {told:?}");
    assert!(
        told.iter().all(|mark| mark.intersect(after).is_none()),
        "{after:?} over {told:?}"
    );
}
