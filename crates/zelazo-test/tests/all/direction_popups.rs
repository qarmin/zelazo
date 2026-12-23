//! Menus at the pointer, one-line fields, notes and title bars where the text runs from the right.

use zelazo_app::{App, Element, Key, Task, ViewCx};
use zelazo_ir::WritingDirection;
use zelazo_test::Harness;
use zelazo_widgets::{
    DockInput, DockNode, DockState, ElementExt, FloatingWindows, MenuItem, Snack, Snackbars, button, context_menu,
    dock, floating_windows, label, nested_menu, snackbar, text_input,
};

type View = fn(&Page, &ViewCx) -> Element<Msg>;

struct Page {
    view: View,
    at: (f32, f32),
    picked: Option<usize>,
    text: String,
    snacks: Snackbars,
    windows: FloatingWindows,
    dock: DockState,
}

#[derive(Clone, Debug)]
enum Msg {
    Pick(usize),
    Other,
    Text(String),
    Dock(DockInput),
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Pick(index) => self.picked = Some(index),
            Msg::Text(text) => self.text = text,
            Msg::Dock(input) => self.dock.apply(input),
            Msg::Other => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(WritingDirection::Rtl, |cx| (self.view)(self, cx))
    }
}

fn open(view: View, at: (f32, f32)) -> Harness<Page> {
    let mut snacks = Snackbars::new("snack");
    drop(snacks.show(Snack::new("Moved to the bin").action("Undo").closable()));
    let mut windows = FloatingWindows::default();
    windows.open("tools", 200.0);
    let page = Page {
        view,
        at,
        picked: None,
        text: String::new(),
        snacks,
        windows,
        dock: DockState::new(DockNode::tabs(["files", "search", "notes"])),
    };
    Harness::new(page).size(400, 300)
}

fn menu(page: &Page, cx: &ViewCx) -> Element<Msg> {
    let items = ["Open", "Move to another folder of the disk"];
    Element::container("page").child(context_menu(cx, "menu", page.at, items, Msg::Pick, Msg::Other))
}

fn nested(page: &Page, cx: &ViewCx) -> Element<Msg> {
    let items = [MenuItem::new("Open"), MenuItem::new("Share").submenu(["Mail", "Link"])];
    Element::container("page").child(nested_menu(cx, "menu", page.at, &items, &[], |_| Msg::Other))
}

#[test]
fn a_menu_opens_to_the_left_of_the_pointer_and_stays_in_the_window() {
    let mut wide = open(menu, (390.0, 40.0));
    let width = wide.rect("menu").unwrap().width;
    for view in [menu as View, nested] {
        let mut h = open(view, (300.0, 40.0));
        let shown = h.rect("menu").unwrap();
        assert_eq!((shown.right(), shown.y), (300.0, 40.0));
        h.assert_clean();
    }
    let mut h = open(menu, (10.0, 290.0));
    let shown = h.rect("menu").unwrap();
    assert_eq!((shown.x, shown.width), (0.0, width), "as wide as with all the room");
    assert_eq!(shown.bottom(), 300.0);
    h.click("menu-item-1").unwrap();
    assert_eq!(h.app().picked, Some(1));
    h.assert_clean();
}

fn field(page: &Page, cx: &ViewCx) -> Element<Msg> {
    Element::container("page")
        .child(
            text_input(cx, "field", "Name", page.text.clone())
                .placeholder("a name")
                .width_chars(10)
                .build()
                .on_input(Msg::Text),
        )
        .child(button(cx, "other", "Other").on_press(Msg::Other))
}

#[test]
fn a_field_types_from_the_right_and_shows_its_right_end_when_it_is_left() {
    let mut h = open(field, (0.0, 0.0));
    let end = h.rect("field").unwrap().right();
    let gap = end - h.rect("field-text").unwrap().right();
    assert!(
        gap > 0.0 && gap < 16.0,
        "the placeholder stands at the right, {gap} from the edge"
    );
    h.click("field").unwrap();
    h.type_text("field", "ab").unwrap();
    assert_eq!(end - h.rect("field-text").unwrap().right(), gap);
    let caret = h.rect("field-caret").unwrap();
    assert!((end - caret.x - gap).abs() <= 1.0, "{caret:?}");

    h.send(Msg::Text("a long name that goes on and on ".repeat(8)));
    let long = |h: &mut Harness<Page>| h.rect("field").unwrap().right() - h.rect("field-text").unwrap().right();
    h.key(Key::Home).unwrap();
    assert!(long(&mut h) < 0.0, "scrolled to the caret at the start");
    h.click("other").unwrap();
    assert_eq!(long(&mut h), gap);
    h.assert_clean();
}

fn note(page: &Page, cx: &ViewCx) -> Element<Msg> {
    let windows = floating_windows(
        cx,
        "windows",
        &page.windows,
        (400.0, 200.0),
        str::to_owned,
        |_| label("inside", "Inside"),
        |_| Msg::Other,
    );
    Element::container("page")
        .child(windows)
        .with_children(snackbar(cx, &page.snacks, |_| Msg::Other))
}

#[test]
fn a_snack_and_a_title_bar_run_from_the_right() {
    let mut h = open(note, (0.0, 0.0));
    let mut x = |key: &str| h.rect(key).unwrap().x;
    assert!(x("snack-text") > x("snack-action") && x("snack-action") > x("snack-close"));
    assert!(x("windows-tools-collapse") > x("windows-tools-title-text"));
    assert!(x("windows-tools-title-text") > x("windows-tools-close"));
    h.assert_clean();
}

fn docked(page: &Page, cx: &ViewCx) -> Element<Msg> {
    let content = |panel: &str| label(&format!("{panel}-content"), panel.to_owned());
    dock(
        cx,
        "dock",
        &page.dock,
        (400.0, 300.0),
        str::to_owned,
        content,
        Msg::Dock,
    )
}

#[test]
fn the_tabs_of_a_dock_begin_at_the_right_and_are_dragged_from_where_they_stand() {
    let mut h = open(docked, (0.0, 0.0));
    let tabs = ["files", "search", "notes"].map(|panel| h.rect(format!("dock-tab-{panel}").as_str()).unwrap());
    assert_eq!(tabs[0].right(), 400.0);
    assert!(tabs[0].x > tabs[1].right() && tabs[1].x > tabs[2].right(), "{tabs:?}");
    assert!(h.rect("dock-close-files").unwrap().x < h.rect("dock-tab-files-label").unwrap().x);
    h.click("dock-tab-notes").unwrap();
    h.rect("notes-content").unwrap();
    h.drag("dock-tab-files", (20.0, 150.0)).unwrap();
    let files = h.rect("dock-tab-files").unwrap();
    assert!(
        (190.0..200.0).contains(&files.right()),
        "split off to the left half: {files:?}"
    );
    h.assert_clean();
}
