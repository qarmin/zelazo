use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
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
