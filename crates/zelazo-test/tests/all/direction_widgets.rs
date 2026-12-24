//! Widgets where the text runs from the right: what stands first is at the right, and Left goes onward.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_layout::ScrollBarLook;
use zelazo_test::Harness;
use zelazo_theme::Color;
use zelazo_widgets::{
    ColorButtonState, ComboOptions, ComboState, DropdownInput, DropdownState, Menu, MenuBarInput, MenuBarState,
    MenuInput, MenuItem, SpinBoxState, SpinInput, TreeInput, TreeRow, TreeState, button, checkbox, collapsing,
    color_button, column, combo_box, dropdown, flatten_tree, label, menu_bar, nested_menu, spin_box, switch, tabs,
    tree_view, with_count,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Toggled(bool),
    Dropdown(DropdownInput),
    Spin(SpinInput),
    Bar(MenuBarInput),
    Nested(MenuInput),
    Tab(usize),
    Fold,
    Tree(TreeInput),
    Direction(WritingDirection),
}

type View = fn(&Mirrored, &ViewCx) -> Element<Msg>;

struct Mirrored {
    view: View,
    direction: WritingDirection,
    on: bool,
    bar: MenuBarState,
    submenus: Vec<usize>,
    tab: usize,
    tree: TreeState,
    rows: Vec<TreeRow>,
}

impl App for Mirrored {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Toggled(on) => self.on = on,
            Msg::Bar(input) => drop(self.bar.apply(input, 2)),
            Msg::Nested(MenuInput::Open(path)) => self.submenus = path,
            Msg::Tab(tab) => self.tab = tab,
            Msg::Direction(direction) => self.direction = direction,
            Msg::Tree(input) => {
                drop(self.tree.apply(input, &self.rows));
                self.rows = folders(&self.tree);
            }
            Msg::Dropdown(_) | Msg::Spin(_) | Msg::Nested(_) | Msg::Fold => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(self.direction, |cx| (self.view)(self, cx))
    }
}

fn open(view: View, direction: WritingDirection) -> Harness<Mirrored> {
    let app = Mirrored {
        view,
        direction,
        on: false,
        bar: MenuBarState::default(),
        submenus: Vec::new(),
        tab: 0,
        rows: folders(&TreeState::default()),
        tree: TreeState::default(),
    };
    Harness::new(app).size(400, 400)
}

fn x(h: &mut Harness<Mirrored>, key: &str) -> f32 {
    h.rect(key).expect("a node of the page").x
}

fn controls(app: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let fruits = ["Apple".to_owned(), "Pear".to_owned()];
    column(
        cx,
        "page",
        Space::Md,
        [
            checkbox(cx, "check", "Check", app.on).on_toggle(Msg::Toggled),
            switch(cx, "switch", "Switch", app.on).on_toggle(Msg::Toggled),
            dropdown(
                cx,
                "fruit",
                "Fruit",
                &fruits,
                DropdownState::default(),
                200.0,
                Msg::Dropdown,
            ),
            spin_box(cx, "spin", "Copies", &SpinBoxState::new(1), 0..=9).build(Msg::Spin),
            collapsing(cx, "fold", "More", true, Msg::Fold, || label("inside", "Inside")),
            with_count(
                cx,
                "mail",
                button(cx, "mail-button", "Mail").on_press(Msg::Fold),
                3,
                "3 new",
            ),
        ],
    )
}

#[test]
fn what_stands_first_in_a_control_is_at_the_start_of_the_text() {
    // Each pair as it stands from left to right in a text that runs so.
    let pairs = [
        ("check-box", "check-label"),
        ("switch-track", "switch-label"),
        ("fruit-value", "fruit-arrow"),
        ("spin-down", "spin-up"),
        ("fold-chevron", "fold-title"),
        ("mail-button", "mail-count"),
    ];
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = open(controls, direction);
        for (first, second) in pairs {
            let in_order = x(&mut h, first) < x(&mut h, second);
            assert_eq!(in_order, direction == WritingDirection::Ltr, "{first} {second}");
        }
        let (fold, body) = (h.rect("fold").unwrap(), h.rect("inside").unwrap());
        let indented = if direction == WritingDirection::Ltr {
            body.x - fold.x
        } else {
            fold.right() - body.right()
        };
        assert_eq!(indented, 18.0);
        h.assert_clean();
    }
}

#[test]
fn a_switch_turned_on_moves_its_thumb_to_the_end_of_the_text() {
    let mut h = open(controls, WritingDirection::Rtl);
    let off = x(&mut h, "switch-thumb");
    h.click("switch").unwrap();
    h.advance(1000);
    assert!(x(&mut h, "switch-thumb") < off);
}

/// In a column each of these gets its whole width and is narrower itself.
fn narrow_controls(_: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let color = ColorButtonState::new(Color::rgb(1, 2, 3));
    let city = ComboState::default();
    let mail = button(cx, "mail-button", "Mail").on_press(Msg::Fold);
    column(
        cx,
        "page",
        Space::Md,
        [
            color_button(cx, "color", "Color", &color, |_| Msg::Fold),
            combo_box(cx, "city", "City", &ComboOptions::new(["Oslo"]), &city).build(|_| Msg::Fold),
            with_count(cx, "mail", mail, 3, "3 new"),
        ],
    )
}

#[test]
fn a_control_narrower_than_its_column_stands_where_the_text_begins() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = open(narrow_controls, direction);
        for key in ["color-button", "city", "mail-button"] {
            let rect = h.rect(key).unwrap();
            match direction {
                WritingDirection::Ltr => assert_eq!(rect.x, 0.0, "{key}"),
                WritingDirection::Rtl => assert_eq!(rect.right(), 400.0, "{key}"),
            }
        }
        let (mail, count) = (h.rect("mail-button").unwrap(), h.rect("mail-count").unwrap());
        assert!(count.x < mail.right() && count.right() > mail.x, "{mail:?} {count:?}");
    }
}

fn bar(app: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let menus = [
        Menu::new("File", ["Open", "Close"]),
        Menu::new("Edit", ["Copy", "Paste"]),
    ];
    column(cx, "page", Space::Md, [menu_bar(cx, "bar", &menus, app.bar, Msg::Bar)])
}

#[test]
fn a_menu_bar_runs_from_the_right_with_its_menus_under_the_right_ends_of_the_titles() {
    let mut h = open(bar, WritingDirection::Rtl);
    assert!(x(&mut h, "bar-0") > x(&mut h, "bar-1"));
    h.click("bar-0").unwrap();
    let (title, menu) = (h.rect("bar-0").unwrap(), h.rect("bar-0-menu").unwrap());
    assert_eq!(menu.right(), title.right());
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().bar.open, Some(1), "Left goes on to the next title");
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().bar.open, Some(0));
    h.assert_clean();
}

fn nested(app: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let items = [MenuItem::new("Open"), MenuItem::new("Share").submenu(["Mail", "Link"])];
    column(
        cx,
        "page",
        Space::Md,
        [nested_menu(
            cx,
            "menu",
            (380.0, 20.0),
            &items,
            &app.submenus,
            Msg::Nested,
        )],
    )
}

#[test]
fn a_submenu_opens_to_the_left_with_the_left_arrow_and_closes_with_the_right_one() {
    let mut h = open(nested, WritingDirection::Rtl);
    h.focus("menu-item-1").unwrap();
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().submenus, [1]);
    let (top, submenu) = (h.rect("menu").unwrap(), h.rect("menu-menu-1").unwrap());
    assert!(submenu.right() <= top.x + 1.0, "{submenu:?} beside {top:?}");
    h.key(Key::Right).unwrap();
    assert!(h.app().submenus.is_empty());
    h.assert_clean();
}

fn many_tabs(app: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let names = (0..12).map(|index| format!("Section {index}"));
    column(
        cx,
        "page",
        Space::Md,
        [tabs(cx, "tabs", names, app.tab).on_select(label("body", "Body"), Msg::Tab)],
    )
}

#[test]
fn every_tab_of_a_row_wider_than_the_window_comes_into_sight_when_it_is_selected() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = open(many_tabs, direction);
        let first = h.rect("tabs-tab-0").unwrap();
        assert_eq!(first.height, 32.0, "its name stays on one line");
        for tab in [11, 5, 0] {
            h.send(Msg::Tab(tab));
            let shown = h.rect(format!("tabs-tab-{tab}").as_str()).unwrap();
            assert!(
                shown.x >= 0.0 && shown.right() <= 400.0,
                "{direction:?} {tab}: {shown:?}"
            );
        }
        assert_eq!(h.rect("tabs-tab-0").unwrap(), first);
        let (one, other) = (x(&mut h, "tabs-tab-0"), x(&mut h, "tabs-tab-1"));
        assert_eq!(one < other, direction == WritingDirection::Ltr);
        h.assert_clean();
    }
}

#[test]
fn the_arrows_go_to_the_tab_at_their_side() {
    for (direction, onward, back) in [
        (WritingDirection::Ltr, Key::Right, Key::Left),
        (WritingDirection::Rtl, Key::Left, Key::Right),
    ] {
        let mut h = open(many_tabs, direction);
        h.focus("tabs-tab-0").unwrap();
        for (key, tab) in [
            (back, 0),
            (onward, 1),
            (onward, 2),
            (back, 1),
            (Key::End, 11),
            (Key::Home, 0),
        ] {
            h.key(key).unwrap();
            assert_eq!(h.app().tab, tab, "{direction:?} {key:?}");
        }
    }
}

struct Folder {
    id: usize,
    inside: Vec<Self>,
}

fn folders(state: &TreeState) -> Vec<TreeRow> {
    let leaf = |id| Folder { id, inside: Vec::new() };
    let roots: Vec<Folder> = (1..=40)
        .map(|id| Folder {
            id,
            inside: vec![leaf(id * 100), leaf(id * 100 + 1)],
        })
        .collect();
    flatten_tree(
        &roots,
        |folder| &folder.inside,
        |folder| folder.id.to_string(),
        |folder| format!("Folder {}", folder.id),
        &state.expanded,
    )
}

fn tree(app: &Mirrored, cx: &ViewCx) -> Element<Msg> {
    let tree = tree_view(cx, "tree", "Folders", &app.rows, 200.0)
        .selected(app.tree.selected_row(&app.rows))
        .build(Msg::Tree);
    column(cx, "page", Space::Md, [tree])
}

#[test]
fn a_tree_grows_from_the_right_and_opens_by_its_marks_and_the_left_arrow() {
    let mut h = open(tree, WritingDirection::Rtl);
    let mark = h.rect("tree-row-0-mark").unwrap();
    assert!(mark.x > h.rect("tree-row-0-label").unwrap().x);
    for (x, rows) in [
        (mark.x + 0.5, 42),
        (mark.right() - 0.5, 40),
        (mark.x - 0.5, 40),
        (mark.center().x, 42),
    ] {
        h.click((x, mark.center().y)).unwrap();
        assert_eq!(h.app().rows.len(), rows, "after a press at {x}");
    }
    let (parent, child) = (h.rect("tree-row-0-label").unwrap(), h.rect("tree-row-1-label").unwrap());
    assert!(child.right() < parent.right(), "indented to the left");
    h.click("tree-row-0-label").unwrap();
    h.key(Key::Right).unwrap();
    assert_eq!(h.app().rows.len(), 40, "Right closes it");
    h.key(Key::Left).unwrap();
    assert_eq!(h.app().rows.len(), 42);
    h.assert_clean();
}

#[test]
fn the_scroll_bar_stands_where_the_lines_end_and_follows_a_change_of_the_direction() {
    let mut h = open(tree, WritingDirection::Ltr);
    let bar = |h: &mut Harness<Mirrored>| {
        let tree = h.layout().unwrap().get(&"tree".into()).unwrap().clone();
        let bars = tree.scroll_bars(ScrollBarLook::default());
        (tree.rect, bars.first().expect("a list longer than its box").track)
    };
    let (list, track) = bar(&mut h);
    assert_eq!(track.right(), list.right() - 2.0);
    h.send(Msg::Direction(WritingDirection::Rtl));
    h.frame().unwrap();
    let (list, track) = bar(&mut h);
    assert_eq!(track.x, list.x + 2.0);
    h.click((track.x + 3.0, track.bottom() - 2.0)).unwrap();
    assert!(
        h.runtime().ui().scroll[&"tree".into()].y > 700.0,
        "the bar takes the press"
    );
    h.send(Msg::Direction(WritingDirection::Ltr));
    h.frame().unwrap();
    assert_eq!(bar(&mut h).1.right(), list.right() - 2.0);
    h.assert_clean();
}
