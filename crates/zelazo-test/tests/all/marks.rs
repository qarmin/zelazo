//! Small widgets through the harness: a segmented choice, a breadcrumb and a count on a button.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{NodeKey, Role};
use zelazo_test::Harness;
use zelazo_widgets::{breadcrumb, button, column, segmented, with_count};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    View(usize),
    Up(usize),
    More,
}

#[derive(Default)]
struct Window {
    view: usize,
    went: Vec<usize>,
    unread: u32,
    equal: bool,
    disabled: bool,
}

const PATH: [&str; 3] = ["Home", "Projects", "A folder with a rather long name"];

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::View(view) => self.view = view,
            Msg::Up(part) => self.went.push(part),
            Msg::More => self.unread += 60,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut views = segmented(cx, "view", "View", ["List", "Columns", "Grid"], self.view).disabled(self.disabled);
        if self.equal {
            views = views.equal();
        }
        let more = button(cx, "more", "More").on_press(Msg::More);
        column(
            cx,
            "root",
            Space::Md,
            [
                views.on_select(Msg::View),
                breadcrumb(cx, "path", "Folder", PATH, Msg::Up),
                with_count(cx, "unread", more, self.unread, format!("{} unread", self.unread)),
            ],
        )
    }
}

#[test]
fn a_segment_is_chosen_by_a_click_and_by_the_arrows() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.click("view-1").unwrap();
    assert_eq!(h.app().view, 1);
    h.focus("view-1").unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().view, 2);
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(h.app().view, 1);
    let tree = h.tree().unwrap();
    let chosen: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.role == Role::RadioButton && node.state.checked == Some(zelazo_ir::CheckState::On))
        .map(|node| node.key.as_str())
        .collect();
    assert_eq!(chosen, ["view-1"]);
    h.assert_clean();
}

#[test]
fn segments_take_the_width_of_their_labels_or_share_it_equally() {
    let widths = |equal: bool| {
        let mut h = Harness::new(Window {
            equal,
            ..Window::default()
        })
        .size(400, 300);
        [0, 1, 2].map(|index| h.rect(format!("view-{index}").as_str()).unwrap().width)
    };
    let own = widths(false);
    assert!(own[1] > own[0] && own[1] > own[2], "{own:?}");
    let shared = widths(true);
    assert!(
        shared.iter().all(|width| (width - shared[0]).abs() <= 1.0),
        "{shared:?}"
    );
    assert!(shared[1] >= own[1], "no label is cut: {shared:?}");
}

#[test]
fn a_disabled_choice_takes_no_click_and_no_focus() {
    let mut h = Harness::new(Window {
        disabled: true,
        ..Window::default()
    })
    .size(400, 300);
    h.click("view-1").unwrap_err();
    h.key(Key::Tab).unwrap();
    assert_eq!(h.runtime().ui().focus.as_ref().map(NodeKey::as_str), Some("path-0"));
    assert_eq!(h.app().view, 0);
}

#[test]
fn every_part_of_a_path_but_the_last_goes_there() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.click("path-1").unwrap();
    h.focus("path-0").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().went, [1, 0]);
    h.key(Key::Tab).unwrap();
    h.key(Key::Tab).unwrap();
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(NodeKey::as_str),
        Some("more"),
        "where the user is takes no focus"
    );
    h.assert_clean();
}

#[test]
fn a_path_wider_than_its_window_ends_in_an_ellipsis_instead_of_running_out() {
    let mut h = Harness::new(Window::default()).size(240, 300);
    let last = h.rect("path-2").unwrap();
    assert!(last.right() <= 240.0, "{last:?}");
    h.assert_clean();
}

#[test]
fn a_count_stands_on_the_corner_and_lets_the_button_be_pressed() {
    let mut h = Harness::new(Window::default()).size(400, 300);
    h.rect("unread-count").unwrap_err();
    h.click("more").unwrap();
    let (button, count) = (h.rect("more").unwrap(), h.rect("unread-count").unwrap());
    assert!(
        count.y < button.y && count.right() > button.right(),
        "{count:?} on {button:?}"
    );
    assert_eq!(h.text("unread-count-text").as_deref(), Some("60"));
    h.click("more").unwrap();
    assert_eq!(h.text("unread-count-text").as_deref(), Some("99+"));
    h.assert_clean();
}
