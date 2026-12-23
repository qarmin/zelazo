use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::Code;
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
