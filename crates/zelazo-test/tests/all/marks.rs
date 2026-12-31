//! Small widgets through the harness: a segmented choice, a breadcrumb, a count on a button and the steps of a process.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{NodeKey, Role};
use zelazo_test::Harness;
use zelazo_widgets::{breadcrumb, button, column, segmented, stepper, with_count};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    View(usize),
    Up(usize),
    Back(usize),
    More,
}

#[derive(Default)]
struct Window {
    view: usize,
    went: Vec<usize>,
    unread: u32,
    step: usize,
    equal: bool,
    disabled: bool,
    unavailable: Option<usize>,
}

const PATH: [&str; 3] = ["Home", "Projects", "A folder with a rather long name"];

const STEPS: [&str; 3] = ["File", "Columns", "Summary of it all"];

impl App for Window {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::View(view) => self.view = view,
            Msg::Up(part) => self.went.push(part),
            Msg::Back(step) => self.step = step,
            Msg::More => self.unread += 60,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut views = segmented(cx, "view", "View", ["List", "Columns", "Grid"], self.view)
            .disabled(self.disabled)
            .unavailable(self.unavailable);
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
                stepper(cx, "import", "Import", STEPS, self.step, Msg::Back),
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
fn an_unavailable_segment_is_passed_by_the_keys_and_takes_no_click() {
    let mut h = Harness::new(Window {
        unavailable: Some(1),
        ..Window::default()
    })
    .size(400, 300);
    h.click("view-1").unwrap_err();
    h.focus("view-0").unwrap();
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(h.app().view, 2);
    h.click("view-0").unwrap();
    assert_eq!(h.app().view, 0);
    h.assert_clean();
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

fn at_step(step: usize, width: u32) -> Harness<Window> {
    Harness::new(Window {
        step,
        ..Window::default()
    })
    .size(width, 300)
}

#[test]
fn a_done_step_goes_back_there_and_the_others_cannot_be_pressed() {
    let mut h = at_step(1, 500);
    h.click("import-2").unwrap();
    h.click("import-1").unwrap();
    assert_eq!(h.app().step, 1);
    h.focus("import-0").unwrap();
    h.key(Key::Enter).unwrap();
    assert_eq!(h.app().step, 0);
    h.click("import-1").unwrap();
    assert_eq!(h.app().step, 0);
    h.assert_clean();
}

#[test]
fn a_step_has_a_check_once_done_and_its_number_until_then() {
    let mut h = at_step(1, 500);
    h.rect("import-0-check").unwrap();
    assert_eq!(h.text("import-1-number").as_deref(), Some("2"));
    let tree = h.tree().unwrap();
    let here: Vec<&str> = tree
        .nodes
        .iter()
        .filter(|node| node.state.selected)
        .map(|node| node.key.as_str())
        .collect();
    assert_eq!(here.last(), Some(&"import-1"));
    let mut h = at_step(STEPS.len(), 500);
    h.rect("import-2-check").unwrap();
    h.assert_clean();
}

#[test]
fn steps_wider_than_their_window_give_up_their_names_and_not_their_numbers() {
    let mut h = at_step(0, 260);
    let last = h.rect("import-2").unwrap();
    assert!(last.right() <= 260.0, "{last:?}");
    for index in 1..STEPS.len() {
        let disc = h.rect(format!("import-{index}-disc").as_str()).unwrap();
        assert!((disc.width - 24.0).abs() < 0.5, "{disc:?}");
    }
    h.assert_clean();
}

#[test]
fn a_stepper_in_a_narrow_row_names_only_the_step_the_user_is_at() {
    let names = |width: u32| {
        let window = Window {
            step: 1,
            ..Window::default()
        };
        let mut h = Harness::new(window).size(width, 300);
        let tree = h.tree().unwrap();
        let labels = ["import-0", "import-1", "import-2"];
        let shown = labels.map(|step| h.text(format!("{step}-label").as_str()));
        let named = labels.map(|step| {
            let node = tree.nodes.iter().find(|node| node.key.as_str() == step).unwrap();
            node.name.clone().unwrap()
        });
        assert_eq!(named, STEPS, "the names stay for a screen reader");
        assert!(h.rect("import").unwrap().right() <= width as f32);
        shown
    };
    assert_eq!(names(420), STEPS.map(|name| Some(name.to_owned())));
    assert_eq!(names(240), [None, Some("Columns".to_owned()), None]);
}
