//! `fading_edges`: a fade over each edge that hides more, gone at the end, never in the way of the pointer.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Overflow, Size, tokens::color};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, fading_edges, tabs, virtual_list};

const TABS: usize = 12;

#[derive(Default)]
struct Bands {
    tab: usize,
    plain: bool,
}

impl App for Bands {
    type Msg = usize;

    fn update(&mut self, tab: usize) -> Task<usize> {
        self.tab = tab;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let fading = |scrolled| {
            if self.plain {
                scrolled
            } else {
                fading_edges(cx, scrolled, color::BACKGROUND)
            }
        };
        let names = (0..TABS).map(|index| format!("Page {index}"));
        let bar = tabs(cx, "pages", names, self.tab).bar(|tab| tab);
        let list = virtual_list(cx, "list", "Rows", 100, 24.0)
            .build(|index| Element::text(format!("row-{index}"), format!("Row {index}")));
        let fixed = Element::container("fixed")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(60.0),
                },
                overflow_y: Overflow::ScrollHidden,
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children((0..5).map(|index| button(cx, format!("b-{index}"), "Press").on_press(index)));
        column(cx, "root", Space::Md, [fading(bar), fading(fixed), fading(list)])
    }
}

fn bands(plain: bool) -> Harness<Bands> {
    let mut h = Harness::new(Bands { plain, tab: 0 }).size(300, 400);
    h.tree().expect("a frame");
    h
}

fn has(h: &mut Harness<Bands>, keys: [&str; 2]) -> [bool; 2] {
    let tree = h.tree().expect("a frame");
    keys.map(|key| tree.nodes.iter().any(|node| node.key.as_str() == key))
}

const ACROSS: [&str; 2] = ["pages-tabs-fade-left", "pages-tabs-fade-right"];
const DOWN: [&str; 2] = ["list-fade-top", "list-fade-bottom"];

#[test]
fn an_edge_fades_only_while_it_hides_more() {
    let mut h = bands(false);
    assert_eq!((has(&mut h, ACROSS), has(&mut h, DOWN)), ([false, true], [false, true]));
    h.scroll("pages-tabs", 100.0, 0.0).unwrap();
    assert_eq!(has(&mut h, ACROSS), [true, true]);
    h.scroll("pages-tabs", 9000.0, 0.0).unwrap();
    h.scroll("list", 0.0, 90_000.0).unwrap();
    assert_eq!((has(&mut h, ACROSS), has(&mut h, DOWN)), ([true, false], [true, false]));
    h.assert_clean();
}

#[test]
fn nothing_fades_where_everything_fits() {
    let mut h = Harness::new(Bands::default()).size(3000, 4000);
    h.tree().unwrap();
    assert_eq!((has(&mut h, ACROSS), has(&mut h, DOWN)), ([false; 2], [false; 2]));
}

#[test]
fn the_widget_keeps_its_place_and_size() {
    let (mut plain, mut faded) = (bands(true), bands(false));
    for key in ["pages-tabs", "pages-tab-3", "fixed", "b-1", "list", "row-2"] {
        assert_eq!(plain.rect(key).unwrap(), faded.rect(key).unwrap(), "{key}");
    }
}

#[test]
fn what_lies_under_a_fade_is_pressed_and_scrolled() {
    let mut h = bands(false);
    let fade = h.rect("fixed-fade-bottom").unwrap();
    let at = (fade.x + 40.0, fade.y + fade.height / 2.0);
    h.click(at).unwrap();
    assert_eq!(h.app().tab, 1, "the button under the fade");
    assert_eq!(h.scroll_at(at.0, at.1, 0.0, 10.0).unwrap(), Some(NodeKey::new("fixed")));
}

#[test]
fn a_tab_reached_by_a_key_or_a_message_stands_clear_of_the_fade_and_a_press_does_not_lose_it() {
    let mut h = bands(false);
    let clear = |h: &mut Harness<Bands>, key: &str| {
        let (tab, bar) = (h.rect(key).unwrap(), h.rect("pages-tabs").unwrap());
        let fades = ACROSS.map(|fade| h.rect(fade).map_or(0.0, |fade| fade.width));
        tab.x >= bar.x + fades[0] && tab.right() <= bar.right() - fades[1]
    };
    h.send(5);
    assert!(clear(&mut h, "pages-tab-5"));
    h.focus("pages-tab-5").unwrap();
    for _ in 0..3 {
        h.key(Key::Right).unwrap();
    }
    assert_eq!(h.app().tab, 8);
    assert!(clear(&mut h, "pages-tab-8"));

    let (tab, bar) = (h.rect("pages-tab-9").unwrap(), h.rect("pages-tabs").unwrap());
    let at = (bar.right() - 1.0, tab.y + tab.height / 2.0);
    let under = h.rect("pages-tab-9").unwrap();
    assert!(under.x < at.0, "{under:?} {bar:?}");
    h.click(at).unwrap();
    assert_eq!(h.app().tab, 9);
}
