//! What a reader can ask of a node: to open and close it, to bring it into sight, to scroll it, to press it.
#![cfg(feature = "accessibility")]

use std::collections::BTreeSet;

use accesskit::{Action, Node, NodeId};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, RevealFocus, Role, Size};
use zelazo_shell::access::{act, node_id, tree_update};
use zelazo_test::{Harness, HarnessError, Side};
use zelazo_widgets::{
    ComboInput, ComboOptions, ComboState, DropdownInput, DropdownState, Menu, MenuBarInput, MenuBarState, MenuInput,
    MenuItem, TableColumn, TreeInput, TreeRow, TreeState, button, collapsing, column, combo_box, dialog, dropdown,
    flatten_tree, label, menu_bar, nested_menu, table, tree_view,
};

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

#[derive(Clone, Debug)]
enum Msg {
    Fold,
    Tree(TreeInput),
    Files(usize),
    Size(DropdownInput),
    City(ComboInput),
    Bar(MenuBarInput),
    Menu(MenuInput),
    Pressed(usize),
}

struct Page {
    unfolded: bool,
    tree: TreeState,
    files: TreeState,
    size: DropdownState,
    cities: ComboOptions,
    city: ComboState,
    bar: MenuBarState,
    menu: Option<Vec<usize>>,
    pressed: Vec<usize>,
}

impl Page {
    fn new() -> Self {
        Self {
            unfolded: false,
            tree: TreeState::default(),
            files: TreeState::default(),
            size: DropdownState::default(),
            cities: ComboOptions::new(["Gdynia", "Opole"]),
            city: ComboState::default(),
            bar: MenuBarState::default(),
            menu: None,
            pressed: Vec::new(),
        }
    }
}

struct Entry(&'static str, &'static [Self]);

const ENTRIES: [Entry; 2] = [Entry("src", &[Entry("main.rs", &[])]), Entry("docs", &[])];

fn rows(expanded: &BTreeSet<String>) -> Vec<TreeRow> {
    let name = |entry: &Entry| entry.0.to_owned();
    flatten_tree(&ENTRIES, |entry| entry.1, name, name, expanded)
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Fold => self.unfolded = !self.unfolded,
            Msg::Tree(input) => {
                let rows = rows(&self.tree.expanded);
                self.tree.apply(input, &rows);
            }
            Msg::Files(row) => {
                let rows = rows(&self.files.expanded);
                self.files.apply(TreeInput::Toggle(row), &rows);
            }
            Msg::Size(input) => drop(self.size.apply(input, &SIZES)),
            Msg::City(input) => drop(self.city.apply(input, &self.cities)),
            Msg::Bar(input) => drop(self.bar.apply(input, 1)),
            Msg::Menu(MenuInput::Open(path)) => self.menu = Some(path),
            Msg::Menu(_) => self.menu = None,
            Msg::Pressed(number) => self.pressed.push(number),
        }
        Task::none()
    }

    fn language(&self) -> Option<String> {
        Some("pl".to_owned())
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let (tree, files) = (rows(&self.tree.expanded), rows(&self.files.expanded));
        let menus = [Menu::new("File", [MenuItem::new("Open")])];
        let page = column(
            cx,
            "page",
            Space::Md,
            [
                menu_bar(cx, "bar", &menus, self.bar, Msg::Bar),
                collapsing(cx, "more", "More", self.unfolded, Msg::Fold, || {
                    label("inside", "Inside")
                }),
                tree_view(cx, "tree", "Tree", &tree).height(80.0).build(Msg::Tree),
                table(
                    cx,
                    "files",
                    "Files",
                    &[TableColumn::new("name", "Name", 120.0)],
                    0,
                    90.0,
                )
                .tree(&files, &self.files)
                .build(
                    |row, _| files.get(row).map_or_default(|row| row.label.clone()),
                    |input| match input {
                        zelazo_widgets::TableInput::Toggle(row) => Msg::Files(row),
                        _ => Msg::Pressed(0),
                    },
                ),
                dropdown(cx, "size", "Size", &SIZES, &self.size, 160.0, Msg::Size),
                combo_box(cx, "city", "City", &self.cities, &self.city).build(Msg::City),
            ],
        );
        let root = Element::container("root").child(page);
        let Some(open) = &self.menu else {
            return root;
        };
        let items = [MenuItem::new("Recent").submenu(["a.txt", "b.txt"])];
        root.child(nested_menu(cx, "menu", (200.0, 10.0), &items, open, Msg::Menu))
    }
}

fn told<A: App>(h: &mut Harness<A>, id: NodeId) -> Node {
    let (update, _) = tree_update(&h.tree().expect("a tree"), "Window");
    let found = update.nodes.into_iter().find(|(node, _)| *node == id);
    found.expect("the node is in the tree").1
}

fn node<A: App>(h: &mut Harness<A>, key: &str) -> Node {
    told(h, node_id(&key.into()))
}

fn ask<A: App>(h: &mut Harness<A>, key: &str, action: Action) {
    act(h, &key.into(), action, None).unwrap_or_else(|error| panic!("{action:?} of {key}: {error}"));
}

#[test]
fn a_reader_opens_and_closes_everything_that_says_whether_it_is_open() {
    for key in [
        "bar-0",
        "more-header",
        "tree-row-0",
        "files-row-0",
        "size-trigger",
        "city",
        "menu-item-0",
    ] {
        let mut h = Harness::new(Page::new()).size(500, 600);
        if key.starts_with("menu") {
            h.send(Msg::Menu(MenuInput::Open(Vec::new())));
        }
        for (action, other, open) in [
            (Action::Expand, Action::Collapse, true),
            (Action::Collapse, Action::Expand, false),
            (Action::Expand, Action::Collapse, true),
        ] {
            let before = node(&mut h, key);
            assert!(
                before.supports_action(action) && !before.supports_action(other),
                "{key}: {action:?}"
            );
            ask(&mut h, key, action);
            assert_eq!(node(&mut h, key).is_expanded(), Some(open), "{key} after {action:?}");
            ask(&mut h, key, action);
            assert_eq!(node(&mut h, key).is_expanded(), Some(open), "{key}: already so");
        }
        assert_eq!(h.app().tree.selected, None, "a row that opens is not selected");
    }
}

#[test]
fn what_has_nothing_to_open_is_not_offered_it() {
    let mut h = Harness::new(Page::new()).size(500, 600);
    for key in ["tree-row-1", "files-row-1", "page"] {
        let node = node(&mut h, key);
        assert!(
            !node.supports_action(Action::Expand) && !node.supports_action(Action::Collapse),
            "{key}"
        );
    }
    let refused = h.set_expanded("tree-row-1", true);
    assert!(matches!(refused, Err(HarnessError::NotExpandable(key)) if key.as_str() == "tree-row-1"));
}

#[test]
fn the_window_says_the_language_of_its_texts() {
    let mut h = Harness::new(Page::new()).size(500, 600);
    assert_eq!(told(&mut h, NodeId(0)).language(), Some("pl"));
    let mut h = Harness::new(Long::default()).size(300, 200);
    assert_eq!(told(&mut h, NodeId(0)).language(), None);
}

const BUTTONS: usize = 40;

/// A long page with a box in its middle that scrolls too and does not follow the focus.
#[derive(Default)]
struct Long {
    asks: bool,
    pressed: Vec<usize>,
}

impl App for Long {
    type Msg = usize;

    fn update(&mut self, number: usize) -> Task<usize> {
        self.pressed.push(number);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let many = |name: &str| {
            let buttons = (0..BUTTONS).map(|n| button(cx, format!("{name}-{n}"), format!("{n}")).on_press(n));
            column(cx, &format!("{name}-column"), Space::Sm, buttons)
        };
        let scrolling = |key: &str, height: f32| {
            Element::new(key, Role::ScrollView).layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                shrink: 0.0,
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(height),
                },
                ..LayoutStyle::default()
            })
        };
        let inner = scrolling("inner", 100.0)
            .child(many("inner"))
            .reveals_focus(RevealFocus::Off);
        let page = scrolling("outer", 140.0).with_children([many("top"), inner, many("bottom")]);
        let under = button(cx, "under", "Under").on_press(BUTTONS);
        let root = column(cx, "root", Space::Sm, [page, under]);
        if !self.asks {
            return root;
        }
        root.child(dialog(cx, "ask", "Delete?", [button(cx, "yes", "Yes").on_press(0)]))
    }
}

fn is_shown(h: &mut Harness<Long>, key: &str, around: &[&str]) -> bool {
    let rect = h.rect(key).expect("it is laid out");
    around.iter().all(|around| {
        let port = h.rect(*around).expect("it is laid out");
        rect.y >= port.y - 0.5 && rect.bottom() <= port.bottom() + 0.5
    })
}

#[test]
fn a_reader_brings_a_node_into_sight_through_every_box_around_it() {
    let mut h = Harness::new(Long::default()).size(300, 200);
    let target = node(&mut h, "inner-30");
    assert!(
        target.supports_action(Action::ScrollIntoView),
        "told of though out of sight"
    );
    assert!(
        !node(&mut h, "under").supports_action(Action::ScrollIntoView),
        "nothing scrolls around it"
    );
    ask(&mut h, "inner-30", Action::ScrollIntoView);
    assert!(is_shown(&mut h, "inner-30", &["inner", "outer"]));
    ask(&mut h, "top-0", Action::ScrollIntoView);
    assert!(is_shown(&mut h, "top-0", &["outer"]));
    assert!(h.app().pressed.is_empty());
}

#[test]
fn a_reader_presses_a_button_that_is_scrolled_out_of_sight() {
    let mut h = Harness::new(Long::default()).size(300, 200);
    ask(&mut h, "inner-30", Action::Click);
    ask(&mut h, "bottom-39", Action::Click);
    ask(&mut h, "top-1", Action::Click);
    assert_eq!(h.app().pressed, [30, 39, 1]);
}

#[test]
fn a_reader_turns_the_pages_of_what_scrolls_and_hears_where_it_stands() {
    let mut h = Harness::new(Long::default()).size(300, 200);
    let start = node(&mut h, "outer");
    assert!(start.supports_action(Action::ScrollDown) && !start.supports_action(Action::ScrollUp));
    assert!(!start.supports_action(Action::ScrollRight));
    assert_eq!((start.scroll_y(), start.scroll_x()), (Some(0.0), None));
    ask(&mut h, "outer", Action::ScrollDown);
    let on = node(&mut h, "outer");
    assert!(
        on.supports_action(Action::ScrollUp) && on.scroll_y() > Some(50.0),
        "{:?}",
        on.scroll_y()
    );
    ask(&mut h, "outer", Action::ScrollUp);
    assert_eq!(node(&mut h, "outer").scroll_y(), Some(0.0));
    while h.scroll_page("outer", Side::Bottom).unwrap() {}
    let end = node(&mut h, "outer");
    assert!(!end.supports_action(Action::ScrollDown));
    assert_eq!(end.scroll_y(), end.scroll_y_max());
}

#[test]
fn a_dialog_over_the_window_is_modal() {
    let mut h = Harness::new(Long {
        asks: true,
        ..Long::default()
    })
    .size(300, 200);
    assert!(node(&mut h, "ask").is_modal());
    assert!(!node(&mut h, "outer").is_modal());
}
