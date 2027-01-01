//! The page every session test drives: buttons, a field and a list that scrolls.

use std::sync::Arc;

use zelazo_app::{App, Element, Handler, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, EventKind, FlexDirection, LayoutStyle, Overflow, Role, Size, Style};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, button, text_input};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Msg {
    Count,
    Open,
    Name(String),
    Slow,
    Done(u32),
    Picked(usize),
}

#[derive(Default)]
pub(crate) struct Page {
    pub(crate) count: u32,
    pub(crate) opened: u32,
    pub(crate) name: String,
    pub(crate) done: Option<u32>,
    pub(crate) picked: Option<usize>,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Count => self.count += 1,
            Msg::Open => self.opened += 1,
            Msg::Name(name) => self.name = name,
            Msg::Slow => return Task::run(|| Msg::Done(7)),
            Msg::Done(value) => self.done = Some(value),
            Msg::Picked(row) => self.picked = Some(row),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = Element::new("list", Role::ScrollView)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(60.0),
                },
                overflow_y: Overflow::Scroll,
                direction: FlexDirection::Column,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..8).map(|i| {
                Element::new(format!("row{i}"), Role::Group)
                    .child(Element::text(format!("row{i}-label"), format!("Row {i}")))
                    .layout(LayoutStyle {
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .on_event(
                        Handler::Map(Arc::new(move |_| Some(Msg::Picked(i)))),
                        EventKind::PointerDown,
                    )
            }));
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(10.0),
                gap: 10.0,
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
            .child(button(cx, "slow", "Slow").on_press(Msg::Slow))
            .child(button(cx, "locked", "Locked").disabled(true).on_press(Msg::Count))
            .child(
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
            )
            .child(list)
    }
}

pub(crate) fn session() -> Session<Page> {
    Session::new(Server::new(Harness::new(Page::default()).size(320, 300).incremental()))
}

pub(crate) fn center<A: App>(session: &mut Session<A>, key: &str) -> (f32, f32) {
    let point = session.harness_mut().rect(key).expect("a laid out node").center();
    (point.x, point.y)
}

pub(crate) fn click(session: &mut Session<Page>, key: &str, at_ms: u64) {
    let (x, y) = center(session, key);
    session.pointer_moved(x, y);
    session.button(true, at_ms);
    session.button(false, at_ms + 20);
}

/// The number of pixels the next frame changes; `None` is the whole window.
pub(crate) fn damaged(session: &mut Session<Page>) -> Option<u32> {
    let paint = session.paint().expect("a frame");
    assert_eq!(paint.rgba.len(), (paint.size.0 * paint.size.1 * 4) as usize);
    paint
        .damage
        .map(|regions| regions.iter().map(|r| r.width * r.height).sum())
}
