//! The numbers of the pages of a result, a banner and the page that stands for an empty list, through the harness.

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_test::{DesignFor, Harness};
use zelazo_theme::{Builtin, Theme};
use zelazo_widgets::{BadgeKind, banner, button, column, pagination, status_page};

const TEXT: &str = "The file changed on the disk while it was open here.";
const KINDS: [(&str, BadgeKind); 6] = [
    ("neutral", BadgeKind::Neutral),
    ("accent", BadgeKind::Accent),
    ("success", BadgeKind::Success),
    ("warning", BadgeKind::Warning),
    ("danger", BadgeKind::Danger),
    ("info", BadgeKind::Info),
];

struct Page {
    count: usize,
    shown: usize,
}

impl App for Page {
    type Msg = usize;

    fn update(&mut self, page: usize) -> Task<usize> {
        self.shown = page;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let banners = KINDS.map(|(key, kind)| {
            let reload = button(cx, format!("{key}-reload"), "Reload").secondary().on_press(0);
            banner(cx, key, kind, TEXT).child(reload)
        });
        let numbers = pagination(cx, "pages", "Pages", (self.count, self.shown), |page| page);
        let nothing = status_page(cx, "nothing", None, "Nothing here", "Add a folder to begin.");
        column(cx, "page", Space::Md, banners.into_iter().chain([numbers, nothing]))
    }
}

fn harness(count: usize, width: u32) -> Harness<Page> {
    Harness::new(Page { count, shown: 0 }).size(width, 1000)
}

#[test]
fn numbers_and_arrows_turn_the_pages_and_the_ends_stop() {
    let mut h = harness(20, 600);
    h.click("pages-previous").unwrap_err();
    h.click("pages-page-19").unwrap();
    assert_eq!(h.app().shown, 19);
    h.click("pages-next").unwrap_err();
    h.click("pages-previous").unwrap();
    assert_eq!(h.app().shown, 18);
    let tree = h.tree().unwrap();
    let selected: Vec<_> = tree.nodes.iter().filter(|node| node.state.selected).collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].key.as_str(), "pages-page-18");
    h.focus("pages-page-17").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().shown, 17);
    h.assert_clean();
}

#[test]
fn the_row_of_numbers_keeps_its_places_while_pages_turn() {
    let mut h = harness(60, 600);
    let next = |h: &mut Harness<Page>| h.rect("pages-next").unwrap();
    for _ in 0..10 {
        h.click("pages-next").unwrap();
    }
    let before = next(&mut h);
    h.click("pages-next").unwrap();
    h.click("pages-next").unwrap();
    assert_eq!(next(&mut h), before, "the arrow stays under the pointer");
}

#[test]
fn a_banner_is_read_out_and_puts_its_button_under_the_text_where_there_is_no_room() {
    let mut wide = harness(3, 700);
    let mut narrow = harness(3, 260);
    let gap = |h: &mut Harness<Page>| {
        let (text, reload) = (h.rect("info-text").unwrap(), h.rect("info-reload").unwrap());
        reload.y - text.bottom()
    };
    assert!(gap(&mut wide) < 0.0 && gap(&mut narrow) >= 0.0);
    let tree = wide.tree().unwrap();
    let node = tree.nodes.iter().find(|node| node.key.as_str() == "info").unwrap();
    assert_eq!((node.role, node.name.as_deref()), (Role::Status, Some(TEXT)));
    wide.assert_clean();
    narrow.assert_clean();
}

#[test]
fn an_empty_page_stands_in_the_middle_and_everything_can_be_read_in_every_theme() {
    for &theme in Builtin::ALL {
        let mut h = harness(12, 700).theme(Theme::builtin(theme));
        let (page, title) = (h.rect("nothing").unwrap(), h.rect("nothing-title").unwrap());
        let middle = |x: f32, width: f32| x + width / 2.0;
        assert!((middle(page.x, page.width) - middle(title.x, title.width)).abs() < 1.0);
        let found = h.design_lints(&DesignFor::Desktop.into()).unwrap();
        assert_eq!(found, [], "{theme:?}");
    }
}
