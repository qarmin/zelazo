//! When a tooltip comes and goes: the pointer rests, a neighbour's follows sooner, anything done closes it.

use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, checkbox, column, context_menu, label, with_tooltip};

#[derive(Clone, Debug)]
enum Msg {
    Menu(bool),
    Pressed,
}

#[derive(Default)]
struct Tools {
    menu: bool,
    builds: AtomicUsize,
}

impl App for Tools {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Menu(shown) = msg {
            self.menu = shown;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.builds.fetch_add(1, Ordering::Relaxed);
        let open = button(cx, "open", "Open").on_press(Msg::Menu(true));
        let off = button(cx, "off", "Paste").disabled(true).on_press(Msg::Pressed);
        let check = checkbox(cx, "inner", "Inner", false).on_toggle(|_| Msg::Pressed);
        let page = column(
            cx,
            "page",
            Space::Md,
            [
                with_tooltip(cx, "open", open, "Opens the menu"),
                with_tooltip(cx, "off", off, "Nothing to paste"),
                with_tooltip(cx, "words", label("words", "Words"), "What the words mean"),
                with_tooltip(cx, "outer", Element::container("outer").child(check), "All of it"),
                button(cx, "plain", "Plain").on_press(Msg::Pressed),
            ],
        );
        if !self.menu {
            return page;
        }
        let pick = |_| Msg::Menu(false);
        page.child(context_menu(
            cx,
            "menu",
            (0.0, 60.0),
            ["One", "Two"],
            pick,
            Msg::Menu(false),
        ))
    }
}

fn tools() -> Harness<Tools> {
    Harness::new(Tools::default()).size(400, 300)
}

fn shows(h: &mut Harness<Tools>, key: &str) -> bool {
    h.rect(format!("{key}-tooltip").as_str()).is_ok()
}

fn rest_on(h: &mut Harness<Tools>, key: &str) {
    h.hover(key).expect("a node to hover");
    h.advance(500);
}

#[test]
fn a_press_closes_the_tooltip_until_the_pointer_comes_again() {
    let mut h = tools();
    rest_on(&mut h, "open");
    assert!(shows(&mut h, "open"));
    h.click("open").unwrap();
    h.rect("menu").unwrap();
    assert!(!shows(&mut h, "open"), "it would lie over the menu it opened");
    h.advance(2_000);
    assert!(!shows(&mut h, "open"), "the pointer did not come anew");
    h.key(Key::Escape).unwrap();
    h.hover("plain").unwrap();
    rest_on(&mut h, "open");
    assert!(shows(&mut h, "open"));
    h.assert_clean();
}

#[test]
fn a_key_and_the_wheel_close_the_tooltip() {
    let mut h = tools();
    rest_on(&mut h, "off");
    h.key(Key::Escape).unwrap();
    assert!(!shows(&mut h, "off"), "after a key");
    h.hover("plain").unwrap();
    rest_on(&mut h, "off");
    assert!(shows(&mut h, "off"));
    let rect = h.rect("off").unwrap();
    h.scroll_at(rect.x + 4.0, rect.y + 4.0, 0.0, 40.0).unwrap();
    assert!(!shows(&mut h, "off"), "after the wheel");
}

#[test]
fn a_key_closes_the_tooltip_the_focus_shows() {
    let mut h = tools();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert!(shows(&mut h, "open"));
    h.key(Key::Enter).unwrap();
    h.rect("menu").unwrap();
    assert!(!shows(&mut h, "open"));
}

#[test]
fn a_moving_pointer_does_not_rest() {
    let mut h = tools();
    for step in 0..10 {
        h.hover(zelazo_test::Selector::At("open".into(), 2.0 + 3.0 * step as f32, 5.0))
            .unwrap();
        h.advance(200);
        assert!(!shows(&mut h, "open"), "step {step}");
    }
    h.advance(300);
    assert!(shows(&mut h, "open"));
    h.hover(zelazo_test::Selector::At("open".into(), 20.0, 5.0)).unwrap();
    assert!(shows(&mut h, "open"), "once it shows, a move over its node leaves it");
}

#[test]
fn the_tooltip_of_a_neighbour_follows_sooner() {
    let mut h = tools();
    rest_on(&mut h, "open");
    h.hover("off").unwrap();
    assert!(!shows(&mut h, "off"), "not for a pointer passing over");
    h.advance(100);
    assert!(shows(&mut h, "off"));
    h.hover("plain").unwrap();
    h.advance(1_000);
    h.hover("open").unwrap();
    h.advance(100);
    assert!(!shows(&mut h, "open"), "the last one is long gone");
}

#[test]
fn what_hears_nothing_has_a_tooltip_too() {
    let mut h = tools();
    let words = h.rect("words").unwrap();
    h.hover((words.x + 3.0, words.y + 3.0)).unwrap();
    h.advance(500);
    assert!(shows(&mut h, "words"), "a label");
    rest_on(&mut h, "off");
    assert!(shows(&mut h, "off"), "a disabled button");
    rest_on(&mut h, "inner");
    assert!(shows(&mut h, "outer"), "a box around the control under the pointer");
    h.assert_clean();
}

#[test]
fn a_pointer_on_its_way_over_tooltips_builds_no_view() {
    let mut h = tools();
    h.runtime_mut().check_views(false);
    let builds = |h: &Harness<Tools>| h.app().builds.load(Ordering::Relaxed);
    h.rect("open").unwrap();
    let before = builds(&h);
    for key in ["open", "off", "words", "open"] {
        h.hover(key).unwrap();
        h.advance(100);
        assert!(!shows(&mut h, key));
    }
    assert_eq!(builds(&h), before);
    h.advance(500);
    assert!(shows(&mut h, "open"));
    assert_eq!(builds(&h), before + 1);
    h.hover("plain").unwrap();
    assert!(!shows(&mut h, "open"));
    assert_eq!(builds(&h), before + 2);
}

#[test]
fn a_hand_that_trembles_on_the_mouse_still_rests() {
    let mut h = tools();
    let at = h.rect("open").unwrap().center();
    h.hover((at.x, at.y)).unwrap();
    for step in 0..6 {
        h.advance(100);
        h.hover((at.x + (step % 2) as f32, at.y + 1.0)).unwrap();
    }
    assert!(shows(&mut h, "open"));
}
