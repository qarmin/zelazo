//! The dock through the harness: a tab dragged onto another group joins it or splits it, with a preview of where it
//! lands while dragging; closing a group's last tab removes the group; a divider drag resizes its split.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{DOCK_TAB_WIDTHS, DockInput, DockNode, DockState, Split, dock, muted};

struct Ide {
    dock: DockState,
}

impl App for Ide {
    type Msg = DockInput;

    fn update(&mut self, input: DockInput) -> Task<DockInput> {
        self.dock.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DockInput> {
        Element::container("root").child(dock(
            cx,
            "dock",
            &self.dock,
            (600.0, 400.0),
            |panel| panel.to_uppercase(),
            |panel| muted(&format!("{panel}-body"), format!("the {panel} panel")),
            |input| input,
        ))
    }
}

fn harness() -> Harness<Ide> {
    Harness::new(Ide {
        dock: DockState::new(DockNode::split(
            Split::Horizontal,
            0.4,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main", "notes"]),
        )),
    })
    .size(620, 420)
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
    let mut h = Harness::new(Ide {
        dock: DockState::new(DockNode::split(
            Split::Horizontal,
            0.4,
            DockNode::tabs(["files"]),
            DockNode::tabs(["x", long, "notes"]),
        )),
    })
    .size(620, 420);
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
    let mut h = Harness::new(Ide {
        dock: DockState::new(DockNode::split(
            Split::Vertical,
            0.03,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main"]),
        )),
    })
    .size(620, 420);
    h.assert_clean();
}
