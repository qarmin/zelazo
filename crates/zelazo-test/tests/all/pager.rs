//! The pager widget: screens a drag turns one at a time, dots that mark the page shown, only the pages near it built.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{button, label, pager};

const WIDTH: f32 = 300.0;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Rested(usize),
    Show(usize),
    Pressed(usize),
}

#[derive(Default)]
struct Screens {
    rested: Vec<usize>,
    wanted: Option<(usize, u64)>,
    from_right: bool,
    buttons: bool,
    pressed: Vec<usize>,
}

impl App for Screens {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Rested(page) => self.rested.push(page),
            Msg::Pressed(page) => self.pressed.push(page),
            Msg::Show(page) => {
                let request = self.wanted.map_or(1, |(_, request)| request + 1);
                self.wanted = Some((page, request));
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let direction = if self.from_right {
            WritingDirection::Rtl
        } else {
            WritingDirection::Ltr
        };
        cx.directed(direction, |cx| {
            let mut screens = pager(cx, "screens", "Screens", 6, (WIDTH, 120.0)).on_page(Msg::Rested);
            if let Some((page, request)) = self.wanted {
                screens = screens.show(page, request);
            }
            screens.build(|index| {
                if self.buttons {
                    button(cx, format!("text-{index}"), format!("Open {index}")).on_press(Msg::Pressed(index))
                } else {
                    label(&format!("text-{index}"), format!("Screen {index}"))
                }
            })
        })
    }
}

fn harness() -> Harness<Screens> {
    Harness::new(Screens::default()).size(320, 200)
}

fn rest(ui: &mut Harness<Screens>) {
    let mut ms = 0;
    while ui.gliding() {
        ui.advance(16);
        ms += 16;
        assert!(ms < 2000, "the page comes to rest");
    }
    ui.frame().expect("a frame at rest");
}

fn shown(ui: &mut Harness<Screens>) -> String {
    let tree = ui.tree().expect("a tree");
    let dots = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "screens-dots")
        .expect("the dots");
    dots.name.clone().unwrap_or_default()
}

fn built(ui: &mut Harness<Screens>) -> Vec<usize> {
    let tree = ui.tree().expect("a tree");
    (0..6)
        .filter(|index| {
            tree.nodes
                .iter()
                .any(|node| node.key.as_str() == format!("text-{index}"))
        })
        .collect()
}

#[test]
fn a_flick_turns_one_screen_and_the_dots_and_the_application_follow() {
    let mut ui = harness();
    assert_eq!(shown(&mut ui), "Page 1 of 6");
    assert_eq!(built(&mut ui), [0, 1], "the screen shown and its neighbour");
    ui.flick(Selector::Point(250.0, 60.0), Selector::Point(150.0, 60.0), 80)
        .expect("a flick");
    rest(&mut ui);
    assert_eq!(shown(&mut ui), "Page 2 of 6");
    assert_eq!(ui.app().rested.last(), Some(&1));
    assert_eq!(built(&mut ui), [0, 1, 2]);
    assert_eq!(ui.text("text-1").as_deref(), Some("Screen 1"));
    ui.assert_clean();
}

#[test]
fn the_application_turns_to_a_screen_and_a_drag_goes_on_from_there() {
    let mut ui = harness();
    ui.send(Msg::Show(4));
    ui.frame().expect("a frame");
    assert_eq!(shown(&mut ui), "Page 5 of 6");
    assert_eq!(built(&mut ui), [3, 4, 5]);
    assert!(ui.app().rested.is_empty(), "the application knows where it turned");
    ui.flick(Selector::Point(100.0, 60.0), Selector::Point(200.0, 60.0), 80)
        .expect("a flick back");
    rest(&mut ui);
    assert_eq!(ui.app().rested.last(), Some(&3));
    assert_eq!(shown(&mut ui), "Page 4 of 6");
    ui.send(Msg::Show(40));
    ui.frame().expect("a frame");
    assert_eq!(shown(&mut ui), "Page 6 of 6", "past the last screen is the last");
    ui.assert_clean();
}

#[test]
fn screens_from_the_right_begin_with_the_first_and_turn_by_a_drag_to_the_right() {
    let mut ui = Harness::new(Screens {
        from_right: true,
        ..Screens::default()
    })
    .size(320, 200);
    assert_eq!(shown(&mut ui), "Page 1 of 6");
    assert_eq!(built(&mut ui), [0, 1]);
    assert!(ui.rect("text-0").unwrap().x >= 0.0);
    let (first, second) = (ui.rect("screens-dot-0").unwrap(), ui.rect("screens-dot-1").unwrap());
    assert!(first.x > second.x);
    ui.flick(Selector::Point(100.0, 60.0), Selector::Point(200.0, 60.0), 80)
        .expect("a flick");
    rest(&mut ui);
    assert_eq!(shown(&mut ui), "Page 2 of 6");
    assert_eq!(ui.app().rested.last(), Some(&1));
    ui.send(Msg::Show(4));
    ui.frame().expect("a frame");
    assert_eq!(
        (shown(&mut ui).as_str(), built(&mut ui)),
        ("Page 5 of 6", vec![3, 4, 5])
    );
    ui.assert_clean();
}

#[test]
fn screens_from_the_right_can_open_on_another_one() {
    let mut ui = Harness::new(Screens {
        from_right: true,
        wanted: Some((2, 1)),
        ..Screens::default()
    })
    .size(320, 200);
    assert_eq!(shown(&mut ui), "Page 3 of 6");
}

#[test]
fn a_pager_opens_on_the_page_the_view_asks_for_from_either_side() {
    for from_right in [false, true] {
        for page in [0, 2, 5] {
            let mut ui = Harness::new(Screens {
                wanted: Some((page, 1)),
                from_right,
                ..Screens::default()
            })
            .size(320, 200);
            assert_eq!(shown(&mut ui), format!("Page {} of 6", page + 1), "{from_right}");
        }
    }
}

/// How far the screen shown is from standing in place.
fn off_by(ui: &mut Harness<Screens>) -> f32 {
    let strip = ui.rect("screens-pages").expect("the strip").x;
    (0..6)
        .filter_map(|index| ui.rect(format!("screens-page-{index}").as_str()).ok())
        .map(|page| (page.x - strip).abs())
        .fold(f32::MAX, f32::min)
}

#[test]
fn tab_into_the_next_screen_turns_to_it() {
    for from_right in [false, true] {
        let mut ui = Harness::new(Screens {
            from_right,
            buttons: true,
            ..Screens::default()
        })
        .size(320, 200);
        ui.frame().unwrap();
        for page in 0..4 {
            ui.press_key(Key::Tab, Modifiers::NONE).unwrap();
            assert_eq!(shown(&mut ui), format!("Page {} of 6", page + 1), "{from_right}");
            assert_eq!(off_by(&mut ui), 0.0, "{from_right}: page {page}");
        }
        assert_eq!(ui.app().rested, [1, 2, 3]);
        ui.press_key(Key::Enter, Modifiers::NONE).unwrap();
        assert_eq!(ui.app().pressed, [3]);
        ui.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
        assert_eq!((shown(&mut ui).as_str(), off_by(&mut ui)), ("Page 3 of 6", 0.0));
        ui.assert_clean();
    }
}

#[test]
fn a_turn_of_the_wheel_turns_one_screen_once_the_wheel_rests() {
    let mut ui = harness();
    ui.scroll_at(150.0, 60.0, 0.0, 60.0).unwrap();
    assert_eq!(off_by(&mut ui), 60.0, "it follows the wheel");
    ui.advance(100);
    ui.scroll_at(150.0, 60.0, 0.0, 60.0).unwrap();
    ui.advance(100);
    assert_eq!(off_by(&mut ui), 120.0, "the wheel may still turn on");
    rest(&mut ui);
    assert_eq!((shown(&mut ui).as_str(), off_by(&mut ui)), ("Page 2 of 6", 0.0));
    assert_eq!(ui.app().rested.last(), Some(&1));

    ui.scroll_at(150.0, 60.0, -60.0, 0.0).unwrap();
    rest(&mut ui);
    assert_eq!((shown(&mut ui).as_str(), off_by(&mut ui)), ("Page 1 of 6", 0.0));

    ui.scroll_at(150.0, 60.0, 4.0, 0.0).unwrap();
    rest(&mut ui);
    assert_eq!(
        (shown(&mut ui).as_str(), off_by(&mut ui)),
        ("Page 1 of 6", 0.0),
        "a finger resting on a touchpad turns nothing"
    );
    ui.assert_clean();
}

#[test]
fn a_wheel_beside_a_turning_screen_does_not_stop_it_halfway() {
    let mut ui = harness();
    ui.flick(Selector::Point(250.0, 60.0), Selector::Point(150.0, 60.0), 80)
        .expect("a flick");
    ui.advance(50);
    ui.scroll_at(150.0, 180.0, 0.0, 60.0).unwrap();
    rest(&mut ui);
    assert_eq!((shown(&mut ui).as_str(), off_by(&mut ui)), ("Page 2 of 6", 0.0));
}

#[test]
fn a_screen_asked_for_or_focused_wins_over_one_still_turning() {
    let turning = || {
        let mut ui = Harness::new(Screens {
            buttons: true,
            ..Screens::default()
        })
        .size(320, 200);
        ui.press_key(Key::Tab, Modifiers::NONE).unwrap();
        ui.scroll_at(150.0, 60.0, 0.0, 60.0).unwrap();
        ui.advance(200);
        assert!(ui.gliding());
        ui
    };
    let mut ui = turning();
    ui.send(Msg::Show(4));
    rest(&mut ui);
    assert_eq!((shown(&mut ui).as_str(), off_by(&mut ui)), ("Page 5 of 6", 0.0));

    let mut ui = turning();
    ui.press_key(Key::Tab, Modifiers::SHIFT).unwrap();
    rest(&mut ui);
    let tree = ui.tree().unwrap();
    let focused = tree.nodes.iter().find(|node| node.focused).unwrap();
    let page = focused
        .key
        .as_str()
        .trim_start_matches("text-")
        .parse::<usize>()
        .unwrap();
    assert_eq!(shown(&mut ui), format!("Page {} of 6", page + 1));
    assert_eq!(off_by(&mut ui), 0.0);
}
