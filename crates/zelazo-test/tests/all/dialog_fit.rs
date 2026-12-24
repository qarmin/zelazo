//! A dialog in a window lower than its content: its title and buttons stay in reach, the rest scrolls.

use zelazo_app::{App, Element, Key, Task, ViewCx};
use zelazo_ir::Overflow;
use zelazo_test::Harness;
use zelazo_widgets::{DialogButton, checkbox, dialog, dialog_buttons, heading};

struct Form {
    rows: usize,
    /// The only part of the dialog is one that scrolls by itself.
    own_list: bool,
    buttons: bool,
}

impl App for Form {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let rows = (0..self.rows)
            .map(|row| checkbox(cx, &format!("row-{row}"), format!("Row {row}"), false).on_toggle(|_| ()));
        let mut body: Vec<Element<()>> = if self.own_list {
            let list = Element::container("list").map_node(|mut node| {
                node.layout.direction = zelazo_ir::FlexDirection::Column;
                node.layout.overflow_y = Overflow::Scroll;
                node
            });
            vec![list.with_children(rows)]
        } else {
            rows.collect()
        };
        if self.buttons {
            body.push(dialog_buttons(cx, "form", None, [(DialogButton::Ok, ())]));
        } else {
            body.insert(0, heading("intro", "Rows"));
        }
        Element::container("root")
            .child(heading("page", "Page"))
            .child(dialog(cx, "form", "Columns", body))
    }
}

const WIDTH: u32 = 900;

fn form(rows: usize, own_list: bool, height: u32) -> Harness<Form> {
    Harness::new(Form {
        rows,
        own_list,
        buttons: true,
    })
    .size(WIDTH, height)
}

#[test]
fn a_dialog_higher_than_its_window_scrolls_between_its_title_and_its_buttons() {
    for own_list in [false, true] {
        let mut h = form(20, own_list, 450);
        let card = h.rect("form").unwrap();
        assert_eq!((card.y, card.height), (0.0, 450.0));
        let (title, ok) = (h.rect("form-title").unwrap(), h.rect("form-ok").unwrap());
        assert!(title.y > 0.0 && ok.bottom() < 450.0, "{title:?} {ok:?}");
        let scrolled = if own_list { "list" } else { "form-body" };
        let body = h.rect(scrolled).unwrap();
        assert!(body.bottom() <= ok.y, "{body:?} {ok:?}");
        h.scroll(scrolled, 0.0, 10_000.0).unwrap();
        let last = h.rect("row-19").unwrap();
        assert!(
            last.bottom() <= body.bottom(),
            "the last row can be reached: {last:?} {body:?}"
        );
        h.click("row-19").unwrap();
        h.click("form-ok").unwrap();
        h.assert_clean();
    }
}

#[test]
fn a_dialog_that_fits_is_as_high_as_its_content_and_does_not_scroll() {
    let mut h = form(3, false, 450);
    let card = h.rect("form").unwrap();
    assert!(
        (card.center().y - 225.0).abs() <= 1.0 && card.height < 300.0,
        "{card:?}"
    );
    let before = h.rect("row-0").unwrap();
    h.scroll("form-body", 0.0, 100.0).unwrap();
    assert_eq!(h.rect("row-0").unwrap(), before);
    h.assert_clean();
}

#[test]
fn the_focus_walks_through_a_scrolled_dialog_and_stays_in_sight() {
    let mut h = form(20, false, 450);
    for _ in 0..20 {
        h.key(Key::Tab).unwrap();
    }
    let (row, body) = (h.rect("row-19").unwrap(), h.rect("form-body").unwrap());
    assert!(row.bottom() <= body.bottom() + 1.0, "{row:?} {body:?}");
}

/// A row of tabs over the page of the open one, which gives way: in a box, or by its minimum height.
struct Tabbed {
    page_scrolls: bool,
}

impl App for Tabbed {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let rows =
            (0..20).map(|row| checkbox(cx, &format!("row-{row}"), format!("Row {row}"), false).on_toggle(|_| ()));
        let list = Element::container("list").with_children(rows).map_node(|mut node| {
            node.layout.direction = zelazo_ir::FlexDirection::Column;
            node.layout.overflow_y = Overflow::Scroll;
            node
        });
        let page = if self.page_scrolls {
            list
        } else {
            Element::container("page-of-tab").child(list).map_node(|mut node| {
                node.layout.direction = zelazo_ir::FlexDirection::Column;
                node.layout.min_size.height = zelazo_ir::Dimension::Px(0.0);
                node
            })
        };
        let buttons = dialog_buttons(cx, "form", None, [(DialogButton::Ok, ())]);
        Element::container("root").child(dialog(cx, "form", "Settings", [heading("tabs", "Tabs"), page, buttons]))
    }
}

#[test]
fn a_part_that_gives_way_scrolls_under_the_tabs_that_stay() {
    for page_scrolls in [false, true] {
        let mut h = Harness::new(Tabbed { page_scrolls }).size(WIDTH, 300);
        h.rect("form-body").unwrap_err();
        let (tabs, list, ok) = (
            h.rect("tabs").unwrap(),
            h.rect("list").unwrap(),
            h.rect("form-ok").unwrap(),
        );
        assert!(
            tabs.bottom() <= list.y && list.bottom() <= ok.y,
            "{tabs:?} {list:?} {ok:?}"
        );
        assert!(ok.bottom() < 300.0 && list.height > 50.0, "{list:?} {ok:?}");
        h.scroll("list", 0.0, 10_000.0).unwrap();
        assert_eq!(h.rect("tabs").unwrap(), tabs);
        assert!(h.rect("row-19").unwrap().bottom() <= list.bottom() + 1.0);
        h.assert_clean();
    }
}

#[test]
fn a_list_that_ends_a_dialog_without_buttons_scrolls_inside_the_window() {
    let mut h = Harness::new(Form {
        rows: 60,
        own_list: true,
        buttons: false,
    })
    .size(WIDTH, 300);
    assert!(h.rect("list").unwrap().bottom() <= 300.0);
    h.scroll("list", 0.0, 10_000.0).unwrap();
    assert!(h.rect("row-59").unwrap().bottom() <= 300.0);
}
