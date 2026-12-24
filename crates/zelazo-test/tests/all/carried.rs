//! A node dragged over others (`Element::carries`, `Element::on_drag_over`) and the picture beside the pointer.

use zelazo_app::{App, DragOver, Element, Key, Modifiers, Offered, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{button, column, drag_picture, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Told(&'static str, DragOver),
    Pressed,
    SourceDropped,
    Forget,
}

#[derive(Default)]
struct Desk {
    /// The file went into the folder: its node is gone.
    filed: bool,
    told: Vec<Msg>,
}

fn place(key: &'static str) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(100.0),
            },
            ..LayoutStyle::default()
        })
        .on_drag_over(move |drag| Some(Msg::Told(key, drag.clone())))
}

impl App for Desk {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.filed |= matches!(msg, Msg::Told("folder", DragOver::Dropped(_)));
        if msg == Msg::Forget {
            self.told.clear();
        } else {
            self.told.push(msg);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let file = (!self.filed).then(|| {
            button(cx, "file", "File")
                .on_press(Msg::Pressed)
                .carries()
                .on_drop(|_| Msg::SourceDropped)
        });
        let shelf = place("shelf")
            .child(label("shelf-name", "Shelf"))
            .child(place("folder"));
        column(cx, "desk", Space::Md, file.into_iter().chain([shelf])).with_children(drag_picture(
            cx,
            "picture",
            |carried| (carried.from.as_str() == "file").then(|| label("picture-name", "File")),
        ))
    }
}

/// What the places were told, and what the file was.
fn told(h: &mut Harness<Desk>) -> Vec<String> {
    let told = h.app().told.clone();
    h.send(Msg::Forget);
    told.iter()
        .map(|msg| match msg {
            Msg::Told(place, DragOver::Over(_)) => format!("over {place}"),
            Msg::Told(place, DragOver::Dropped(_)) => format!("dropped on {place}"),
            Msg::Told(place, DragOver::Left) => format!("left {place}"),
            Msg::Pressed => "pressed".to_owned(),
            Msg::SourceDropped => "the file let go".to_owned(),
            Msg::Forget => "forget".to_owned(),
        })
        .collect()
}

fn desk() -> Harness<Desk> {
    Harness::new(Desk::default()).size(320, 320)
}

fn middle(h: &mut Harness<Desk>, key: &str) -> (f32, f32) {
    let center = h.rect(key).unwrap_or_default().center();
    (center.x, center.y)
}

#[test]
fn the_innermost_node_under_the_pointer_hears_what_is_carried_over_it_and_dropped() {
    let mut h = desk();
    let (x, y) = middle(&mut h, "file");
    h.press_down(Selector::Point(x, y)).unwrap();
    h.drag_to(x + 1.0, y).unwrap();
    assert!(h.rect("picture").is_err(), "a hand that shakes carries nothing");
    let (x, y) = middle(&mut h, "shelf-name");
    h.drag_to(x, y).unwrap();
    assert_eq!(told(&mut h), ["over shelf"]);
    let picture = h.rect("picture").unwrap();
    assert!(picture.x > x && picture.y > y, "{picture:?} beside {x} {y}");
    let (x, y) = middle(&mut h, "folder");
    h.drag_to(x, y).unwrap();
    let folder = h.rect("folder").unwrap();
    let Some(Msg::Told("folder", DragOver::Over(offered))) = h.app().told.last().cloned() else {
        panic!("{:?}", h.app().told);
    };
    let expected = Offered {
        from: "file".into(),
        x: x - folder.x,
        y: y - folder.y,
        width: folder.width,
        height: folder.height,
        held: Modifiers::NONE,
    };
    assert_eq!(offered, expected);
    assert_eq!(told(&mut h), ["left shelf", "over folder"]);
    h.assert_clean();
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(
        told(&mut h),
        ["dropped on folder"],
        "the file is gone before its own end"
    );
    h.rect("picture").unwrap_err();
    h.assert_clean();
}

#[test]
fn the_node_dropped_on_hears_before_the_one_dragged_and_a_click_stays_a_click() {
    let mut h = desk();
    h.click("file").unwrap();
    assert_eq!(told(&mut h), ["pressed"]);
    let (x, y) = middle(&mut h, "shelf-name");
    h.drag("file", Selector::Point(x, y)).unwrap();
    let heard = told(&mut h);
    let end = heard
        .iter()
        .skip_while(|heard| *heard == "over shelf")
        .collect::<Vec<_>>();
    assert_eq!(end, ["dropped on shelf", "the file let go"]);
}

#[test]
fn escape_and_a_pointer_that_leaves_the_window_give_the_drag_up() {
    let give_up: [&dyn Fn(&mut Harness<Desk>); 2] = [
        &|h| {
            h.key(Key::Escape).unwrap();
        },
        &|h| h.pointer_leave(),
    ];
    for give_up in give_up {
        let mut h = desk();
        let (from, to) = (middle(&mut h, "file"), middle(&mut h, "folder"));
        h.press_down(Selector::Point(from.0, from.1)).unwrap();
        h.drag_to(to.0, to.1).unwrap();
        told(&mut h);
        give_up(&mut h);
        assert_eq!(told(&mut h), ["left folder"]);
        h.rect("picture").unwrap_err();
        h.drag_to(to.0 + 5.0, to.1).unwrap();
        h.release(Selector::Point(to.0, to.1)).unwrap();
        assert_eq!(told(&mut h), Vec::<String>::new(), "nothing is dropped after that");
    }
}

#[test]
fn random_input_on_what_can_be_carried_leaves_no_stale_frame() {
    for seed in 1..=3 {
        let mut h = desk();
        assert_eq!(h.monkey(seed, 80), Ok(()));
    }
}
