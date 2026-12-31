use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{Code, Dimension, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{column, tabs};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Select(usize),
    Close(usize),
}

struct Editor {
    files: Vec<&'static str>,
    current: usize,
}

impl App for Editor {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Select(index) => self.current = index,
            Msg::Close(index) => {
                self.files.remove(index);
                self.current = self.current.min(self.files.len().saturating_sub(1));
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let icons = self.files.iter().map(|_| Some("file.png"));
        let bar = tabs(cx, "files", self.files.clone(), self.current)
            .icons(icons)
            .closable_bar(Msg::Select, Msg::Close);
        column(cx, "root", Space::Md, [bar])
    }
}

#[test]
fn a_bar_has_no_panel_and_a_tab_has_an_icon_a_label_and_a_close_button() {
    let mut h = Harness::new(Editor {
        files: vec!["main.rs", "lib.rs"],
        current: 0,
    })
    .size(400, 200);
    let tree = h.tree().unwrap();
    let problems: Vec<_> = tree
        .diagnostics
        .iter()
        .filter(|d| d.code != Code::MissingAsset)
        .collect();
    assert!(problems.is_empty(), "{problems:?}");
    for key in ["files-tab-1-icon", "files-tab-1-label", "files-tab-1-close"] {
        assert!(tree.nodes.iter().any(|n| n.key.as_str() == key), "{key}");
    }
    assert!(!tree.nodes.iter().any(|n| n.key.as_str() == "files-panel"));
}

#[test]
fn pressing_close_closes_only_that_tab_and_pressing_the_tab_selects_it() {
    let mut h = Harness::new(Editor {
        files: vec!["main.rs", "lib.rs"],
        current: 0,
    })
    .size(400, 200);
    assert_eq!(h.click("files-tab-1-close").unwrap(), Some(Msg::Close(1)));
    assert_eq!(h.app().files, ["main.rs"]);
    assert_eq!(h.click("files-tab-0").unwrap(), Some(Msg::Select(0)));
}

#[test]
fn a_tab_cut_by_the_edge_comes_whole_into_sight_when_it_is_picked() {
    let editor = || Editor {
        files: vec!["main.rs", "lib.rs", "a_module_of_the_library.rs", "tests.rs"],
        current: 0,
    };
    let mut h = Harness::new(editor()).size(300, 200);
    let cut = h.rect("files-tab-2").unwrap();
    assert!(cut.x < 290.0 && cut.right() > 300.0, "{cut:?}");
    h.click(Selector::Point(cut.x + 10.0, cut.y + cut.height / 2.0))
        .unwrap();
    let shown = h.rect("files-tab-2").unwrap();
    assert_eq!(h.app().current, 2);
    assert!(shown.x >= 0.0 && shown.right() <= 300.0, "{shown:?}");
    h.key(Key::End).unwrap();
    assert_eq!(h.app().current, 3);
    assert!(h.rect("files-tab-3").unwrap().right() <= 300.0);
    h.key(Key::Home).unwrap();
    assert!(h.rect("files-tab-0").unwrap().x >= 0.0);
}

#[test]
fn a_tab_selected_by_a_message_comes_into_sight_and_a_scroll_by_the_user_stays() {
    let files = || (0..12).map(|_| "module.rs").collect();
    let mut h = Harness::new(Editor {
        files: files(),
        current: 9,
    })
    .size(300, 200);
    let shows = |h: &mut Harness<Editor>, key: &str| {
        let tab = h.rect(key).unwrap();
        tab.x >= 0.0 && tab.right() <= 300.0
    };
    assert!(shows(&mut h, "files-tab-9"), "selected from the start");
    h.send(Msg::Select(1));
    assert!(shows(&mut h, "files-tab-1"));
    h.scroll("files-tabs", 5000.0, 0.0).unwrap();
    assert!(!shows(&mut h, "files-tab-1"));
    h.hover("files-tab-11").unwrap();
    h.send(Msg::Close(11));
    assert!(!shows(&mut h, "files-tab-1"), "another view of the same selection");
}

#[test]
fn a_tab_row_below_the_edge_does_not_scroll_the_page_to_itself() {
    let mut h = Harness::new(Page).size(300, 200);
    assert!(h.rect("files-tabs").unwrap().y > 200.0);
    assert!(h.rect("files-tab-5").unwrap().right() <= 300.0);
}

struct Page;

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let above = Element::container("above").layout(LayoutStyle {
            min_size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(400.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        let row = tabs(cx, "files", ["module.rs"; 6], 5).bar(|_| ());
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .reveals_focus(RevealFocus::Nearest)
            .with_children([above, row])
    }
}

#[test]
fn the_middle_button_closes_the_tab_under_it() {
    let mut h = Harness::new(Editor {
        files: vec!["main.rs", "lib.rs"],
        current: 0,
    })
    .size(400, 200);
    assert_eq!(h.middle_click("files-tab-1").unwrap(), Some(Msg::Close(1)));
    assert_eq!(h.app().files, ["main.rs"]);
}

const LONG: &str = "minutes of the yearly meeting of the owners of the house, second version.txt";

struct Documents {
    current: usize,
}

impl App for Documents {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Select(index) = msg {
            self.current = index;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let bar = tabs(cx, "files", ["notes.txt", LONG, "list.txt"], self.current)
            .hints([Some("/home/jan/notes.txt"), None, None])
            .widest_label(160.0)
            .closable_bar(Msg::Select, Msg::Close);
        column(cx, "root", Space::Md, [bar])
    }
}

fn hint_of(h: &mut Harness<Documents>, tab: usize) -> Option<String> {
    h.hover(format!("files-tab-{tab}").as_str()).expect("the tab");
    h.advance(zelazo_app::TOOLTIP_DELAY_MS);
    let key = format!("files-tab-{tab}-tooltip-text");
    let tree = h.tree().expect("a tree");
    let text = tree.nodes.iter().find(|n| n.key.as_str() == key);
    text.and_then(|n| n.text.clone())
}

#[test]
fn a_long_label_is_cut_and_said_whole_in_the_hint_of_its_tab() {
    let mut h = Harness::new(Documents { current: 0 }).size(480, 200);
    assert!(h.rect("files-tab-1-label").unwrap().width <= 160.0);
    assert!(
        h.rect("files-tab-2").unwrap().right() <= 480.0,
        "the other tabs stay in sight"
    );
    assert_eq!(hint_of(&mut h, 0).as_deref(), Some("/home/jan/notes.txt"));
    assert_eq!(hint_of(&mut h, 1).as_deref(), Some(LONG));
    assert_eq!(hint_of(&mut h, 2), None);
    h.assert_clean();
}

#[test]
fn tabs_with_hints_are_still_neighbours_for_the_keyboard() {
    let mut h = Harness::new(Documents { current: 0 }).size(480, 200);
    h.focus("files-tab-0").unwrap();
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().current, 1);
    h.key(Key::End).unwrap();
    assert_eq!(h.app().current, 2);
    h.key(Key::Home).unwrap();
    assert_eq!(h.app().current, 0);
    assert!(hint_of(&mut h, 0).is_some());
    h.focus("files-tab-0").unwrap();
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().current, 1, "also from a tab whose hint shows");
}
