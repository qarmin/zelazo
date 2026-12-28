//! The dock through the harness: a tab dragged onto another group joins it or splits it, with a preview of where it
//! lands while dragging; closing a group's last tab removes the group; a divider drag resizes its split.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Limits, WritingDirection};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{DOCK_TAB_WIDTHS, DockInput, DockNode, DockState, Split, dock, muted};

struct Ide {
    dock: DockState,
    direction: WritingDirection,
}

impl App for Ide {
    type Msg = DockInput;

    fn update(&mut self, input: DockInput) -> Task<DockInput> {
        self.dock.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DockInput> {
        let dock = |cx: &ViewCx| {
            dock(
                cx,
                "dock",
                &self.dock,
                (600.0, 400.0),
                str::to_uppercase,
                |panel| muted(&format!("{panel}-body"), format!("the {panel} panel")),
                |input| input,
            )
        };
        Element::container("root").child(cx.directed(self.direction, dock))
    }
}

fn open(root: DockNode, direction: WritingDirection) -> Harness<Ide> {
    let dock = DockState::new(root);
    Harness::new(Ide { dock, direction }).size(620, 420)
}

fn harness() -> Harness<Ide> {
    open(
        DockNode::split(
            Split::Horizontal,
            0.4,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main", "notes"]),
        ),
        WritingDirection::Ltr,
    )
}

fn groups(h: &Harness<Ide>) -> Vec<Vec<String>> {
    let room = zelazo_layout::Rect::new(0.0, 0.0, 1.0, 1.0);
    zelazo_widgets::place(&h.app().dock.root, room, 0.0, &mut String::new())
        .0
        .into_iter()
        .map(|group| group.panels)
        .collect()
}

#[test]
fn a_tab_dropped_on_an_edge_splits_the_group_and_on_the_tabs_joins_it() {
    let mut h = harness();
    h.assert_clean();
    let notes = h.rect("dock-tab-notes").unwrap();
    let files = h.rect("dock-group-0").unwrap();
    h.press_down("dock-tab-notes").unwrap();
    h.drag_to(files.x + files.width / 2.0, files.bottom() - 20.0).unwrap();
    let preview = h.rect("dock-drop").unwrap();
    assert!(
        preview.y > files.y + files.height / 3.0 && (preview.height - files.height / 2.0).abs() < 1.0,
        "the lower half of the files group lights up: {preview:?}"
    );
    h.release(Selector::Point(files.x + files.width / 2.0, files.bottom() - 20.0))
        .unwrap();
    assert_eq!(groups(&h), [vec!["files"], vec!["notes"], vec!["main"]]);
    assert!(h.rect("dock-drop").is_err(), "no preview after the drop");
    h.assert_clean();

    let main_tabs = h.rect("dock-tabs-1").unwrap();
    h.drag(
        "dock-tab-notes",
        Selector::Point(main_tabs.x + main_tabs.width - 30.0, main_tabs.y + 10.0),
    )
    .unwrap();
    assert_eq!(
        groups(&h),
        [vec!["files"], vec!["main", "notes"]],
        "joined, and the empty group is gone"
    );
    assert!(h.rect("notes-body").is_ok(), "the moved tab is the shown one");
    assert!(notes.width > 0.0);
    h.assert_clean();
}

#[test]
fn a_press_that_jitters_on_its_tab_shows_the_tab_and_no_preview() {
    let mut h = harness();
    let notes = h.rect("dock-tab-notes").unwrap();
    h.press_down(Selector::Point(notes.x + 20.0, notes.y + 10.0)).unwrap();
    h.drag_to(notes.x + 23.0, notes.y + 11.0).unwrap();
    assert!(h.rect("dock-drop").is_err(), "no preview while still on the tab");
    h.release(Selector::Point(notes.x + 23.0, notes.y + 11.0)).unwrap();
    assert_eq!(groups(&h), [vec!["files"], vec!["main", "notes"]], "nothing moved");
    assert!(h.rect("notes-body").is_ok(), "but the tab is shown");
    assert!(h.app().dock.dragging.is_none());
    h.assert_clean();
}

#[test]
fn closing_tabs_and_dragging_a_divider_change_the_layout() {
    let mut h = harness();
    h.click("dock-close-files").unwrap();
    assert_eq!(groups(&h), [vec!["main", "notes"]]);
    assert_eq!(
        h.rect("dock-group-").unwrap().width,
        600.0,
        "the last group takes the whole dock"
    );
    h.click("dock-tab-notes").unwrap();
    assert!(
        h.rect("notes-body").is_ok() && h.rect("main-body").is_err(),
        "only the shown panel is built"
    );

    let mut h = harness();
    let divider = h.rect("dock-divider-").unwrap();
    let y = divider.y + 100.0;
    h.drag(
        Selector::Point(divider.x + 3.0, y),
        Selector::Point(divider.x + 3.0 + 120.0, y),
    )
    .unwrap();
    let left = h.rect("dock-group-0").unwrap();
    assert!((left.width - (240.0 - 2.4 + 120.0)).abs() < 2.0, "{left:?}");
    h.assert_clean();
}

#[test]
fn tabs_take_the_width_of_their_titles_within_limits_and_a_drop_finds_them_there() {
    let long = "a-panel-whose-title-is-far-too-long-for-any-tab";
    let mut h = open(
        DockNode::split(
            Split::Horizontal,
            0.4,
            DockNode::tabs(["files"]),
            DockNode::tabs(["x", long, "notes"]),
        ),
        WritingDirection::Ltr,
    );
    h.assert_clean();
    let (x, title, notes) = (
        h.rect("dock-tab-x").unwrap(),
        h.rect(format!("dock-tab-{long}").as_str()).unwrap(),
        h.rect("dock-tab-notes").unwrap(),
    );
    let files = h.rect("dock-tab-files").unwrap();
    assert_eq!(x.width, DOCK_TAB_WIDTHS.0, "a one-letter title gets the narrowest tab");
    assert_eq!(title.width, DOCK_TAB_WIDTHS.1, "a long title is cut at the widest");
    assert!(
        files.width > DOCK_TAB_WIDTHS.0 && files.width < DOCK_TAB_WIDTHS.1,
        "{files:?}"
    );
    assert!(notes.x > title.x + title.width, "{title:?} {notes:?}");

    h.press_down(Selector::Point(notes.x + notes.width - 30.0, notes.y + 10.0))
        .unwrap();
    h.drag_to(notes.x + notes.width - 27.0, notes.y + 11.0).unwrap();
    assert!(h.rect("dock-drop").is_err(), "still on its own tab near its right end");
    h.release(Selector::Point(notes.x + notes.width - 27.0, notes.y + 11.0))
        .unwrap();
    h.rect("notes-body").unwrap();
    h.assert_clean();
}

#[test]
fn a_group_squeezed_to_its_tab_bar_clips_its_panel() {
    let mut h = open(
        DockNode::split(
            Split::Vertical,
            0.03,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main"]),
        ),
        WritingDirection::Ltr,
    );
    h.assert_clean();
}

const MANY: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];

/// Six tabs in a row that has room for about three, beside a group of one.
fn crowded(direction: WritingDirection) -> Harness<Ide> {
    let root = DockNode::split(Split::Horizontal, 0.5, DockNode::tabs(MANY), DockNode::tabs(["files"]));
    open(root, direction)
}

/// How much of the tab of `panel` the row leaves in sight.
fn shown(h: &mut Harness<Ide>, panel: &str) -> f32 {
    let tab = h.rect(format!("dock-tab-{panel}").as_str());
    let (Ok(bar), Ok(tab)) = (h.rect("dock-tabs-0"), tab) else {
        return 0.0;
    };
    (tab.right().min(bar.right()) - tab.x.max(bar.x)).max(0.0) / tab.width
}

#[test]
fn a_row_with_too_many_tabs_scrolls_and_shows_the_active_one() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = crowded(direction);
        assert_eq!((shown(&mut h, "first"), shown(&mut h, "sixth")), (1.0, 0.0));
        h.send(DockInput::Activate("sixth".into()));
        assert_eq!((shown(&mut h, "first"), shown(&mut h, "sixth")), (0.0, 1.0));
        let bar = h.rect("dock-tabs-0").unwrap();
        let back = if direction == WritingDirection::Ltr {
            -2000.0
        } else {
            2000.0
        };
        h.scroll_at(bar.x + 20.0, bar.y + 10.0, back, 0.0).unwrap();
        assert_eq!(shown(&mut h, "first"), 1.0, "the wheel is left alone");
        h.assert_clean();
    }
}

#[test]
fn the_active_tab_stays_in_sight_when_its_group_gets_narrower() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let panels = DockNode::tabs(["files", "main", "notes"]);
        let mut h = open(
            DockNode::split(Split::Horizontal, 0.6, panels, DockNode::tabs(["log"])),
            direction,
        );
        h.click("dock-tab-notes").unwrap();
        for percent in [30.0, 20.0] {
            h.set_value("dock-divider-", percent).unwrap();
            h.advance(1000);
            assert_eq!(shown(&mut h, "notes"), 1.0, "{direction:?} at {percent}");
        }
    }
}

#[test]
fn of_two_tabs_activated_before_a_frame_the_second_is_in_sight() {
    let mut h = crowded(WritingDirection::Ltr);
    h.tree().unwrap();
    h.send(DockInput::Activate("sixth".into()));
    h.send(DockInput::Activate("second".into()));
    assert_eq!(shown(&mut h, "second"), 1.0);
}

#[test]
fn a_tab_of_a_scrolled_row_is_dragged_from_where_it_stands() {
    for direction in [WritingDirection::Ltr, WritingDirection::Rtl] {
        let mut h = crowded(direction);
        h.send(DockInput::Activate("sixth".into()));
        let fifth = h.rect("dock-tab-fifth").unwrap();
        let past_the_middle = if direction == WritingDirection::Ltr { 0.4 } else { 0.6 };
        h.press_down("dock-tab-sixth").unwrap();
        h.drag_to(fifth.x + fifth.width * past_the_middle, fifth.y + 10.0)
            .unwrap();
        let mark = h.rect("dock-drop").unwrap();
        let edge = if direction == WritingDirection::Ltr {
            fifth.x
        } else {
            fifth.right()
        };
        assert!((mark.x + mark.width / 2.0 - edge).abs() <= 2.0, "{mark:?} {fifth:?}");
        h.release(Selector::Point(fifth.x + fifth.width * past_the_middle, fifth.y + 10.0))
            .unwrap();
        assert_eq!(groups(&h)[0], ["first", "second", "third", "fourth", "sixth", "fifth"]);
        assert_eq!(shown(&mut h, "sixth"), 1.0);
        h.assert_clean();
    }
}

#[test]
fn a_tab_held_at_the_edge_of_its_row_is_carried_to_a_place_out_of_sight() {
    let mut h = crowded(WritingDirection::Ltr);
    let bar = h.rect("dock-tabs-0").unwrap();
    h.press_down("dock-tab-first").unwrap();
    h.drag_to(bar.right() - 4.0, bar.y + 10.0).unwrap();
    for _ in 0..40 {
        h.advance(100);
    }
    h.release(Selector::Point(bar.right() - 4.0, bar.y + 10.0)).unwrap();
    assert_eq!(groups(&h)[0], ["second", "third", "fourth", "fifth", "sixth", "first"]);
    assert_eq!(shown(&mut h, "first"), 1.0);
    h.assert_clean();
}

#[test]
fn ctrl_shift_page_keys_move_the_focused_tab_and_keep_it_in_sight() {
    let mut h = crowded(WritingDirection::Ltr);
    h.click("dock-tab-first").unwrap();
    let held = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };
    for _ in 0..7 {
        h.press_key(Key::PageDown, held).unwrap();
        assert_eq!(shown(&mut h, "first"), 1.0);
    }
    assert_eq!(groups(&h)[0], ["second", "third", "fourth", "fifth", "sixth", "first"]);
    h.press_key(Key::PageUp, held).unwrap();
    assert_eq!(groups(&h)[0], ["second", "third", "fourth", "fifth", "first", "sixth"]);
    h.key(Key::PageUp).unwrap();
    assert_eq!(groups(&h)[0][4], "first", "only with both keys held");
    h.assert_clean();
}

#[test]
fn the_middle_button_closes_a_tab() {
    let mut h = harness();
    h.middle_click("dock-tab-files").unwrap();
    assert_eq!(groups(&h), [vec!["main", "notes"]]);
}

#[test]
fn a_divider_is_set_outright_within_the_limits_it_tells() {
    let mut h = harness();
    let tree = h.tree().unwrap();
    let divider = tree
        .nodes
        .iter()
        .find(|node| node.key.as_str() == "dock-divider-")
        .unwrap();
    assert_eq!(divider.state.limits(), Some(&Limits::new(10.0, 90.0, 0.0)));
    for (asked, width) in [(50.0, 297.0), (100.0, 534.6)] {
        h.set_value("dock-divider-", asked).unwrap();
        let left = h.rect("dock-group-0").unwrap().width;
        assert!((left - width).abs() < 1.0, "{asked}: {left}");
    }
}
