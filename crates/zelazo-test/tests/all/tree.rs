//! The tree widget through the harness: expanding by the mark and by keys, selection by id, a huge hierarchy.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector, TreeDump};
use zelazo_widgets::{TreeInput, TreeOutcome, TreeRow, TreeState, column, flatten_tree, tree_view};

struct Folder {
    id: String,
    children: Vec<Self>,
}

/// A thousand folders of a thousand files each: a million nodes, of which only the expanded ones are visited.
fn hierarchy() -> Vec<Folder> {
    (0..1000)
        .map(|f| Folder {
            id: format!("folder-{f:04}"),
            children: (0..1000)
                .map(|i| Folder {
                    id: format!("folder-{f:04}/file-{i:04}"),
                    children: Vec::new(),
                })
                .collect(),
        })
        .collect()
}

struct Browser {
    roots: Vec<Folder>,
    state: TreeState,
    rows: Vec<TreeRow>,
    opened: Option<String>,
    openings: usize,
}

impl Browser {
    fn new() -> Self {
        let mut browser = Self {
            roots: hierarchy(),
            state: TreeState::default(),
            rows: Vec::new(),
            opened: None,
            openings: 0,
        };
        browser.flatten();
        browser
    }

    fn flatten(&mut self) {
        self.rows = flatten_tree(
            &self.roots,
            |folder| &folder.children,
            |folder| folder.id.clone(),
            |folder| folder.id.rsplit('/').next().unwrap_or_default().to_owned(),
            &self.state.expanded,
        );
    }
}

impl App for Browser {
    type Msg = TreeInput;

    fn update(&mut self, input: TreeInput) -> Task<TreeInput> {
        if let TreeOutcome::Activated(id) = self.state.apply(input, &self.rows) {
            self.opened = Some(id);
            self.openings += 1;
        }
        self.flatten();
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TreeInput> {
        let tree = tree_view(cx, "files", "Files", &self.rows)
            .height(200.0)
            .selected(self.state.selected_row(&self.rows))
            .reveal_selected(self.state.reveal)
            .build(|input| input);
        column(cx, "page", Space::Md, [tree])
    }
}

fn node<'a>(tree: &'a TreeDump, key: &str) -> &'a zelazo_test::TreeNode {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .unwrap_or_else(|| panic!("no node {key}"))
}

fn harness() -> Harness<Browser> {
    Harness::new(Browser::new()).size(320, 240)
}

#[test]
fn the_mark_expands_a_folder_and_its_children_are_indented() {
    let mut h = harness();
    assert_eq!(h.app().rows.len(), 1000);
    let tree = h.tree().unwrap();
    assert!(tree.nodes.len() < 80, "{} nodes for a thousand rows", tree.nodes.len());
    let mark = node(&tree, "files-row-1-mark").rect;
    h.click(Selector::Point(mark.x + 4.0, mark.y + 4.0)).unwrap();
    assert!(h.app().state.expanded.contains("folder-0001"));
    assert_eq!(h.app().rows.len(), 2000);
    let tree = h.tree().unwrap();
    assert_eq!(node(&tree, "files-row-1").state.expanded, Some(true));
    let parent = node(&tree, "files-row-1-label").rect.x;
    let child = node(&tree, "files-row-2-label").rect.x;
    assert_eq!(child - parent, zelazo_theme::ControlSizes::default().tree_indent);
    assert_eq!(h.text("files-row-2-label").as_deref(), Some("file-0000"));
    h.assert_clean();
}

#[test]
fn keys_walk_and_open_the_hierarchy_and_the_selection_follows_its_id() {
    let mut h = harness();
    h.focus("files").unwrap();
    for key in [Key::Down, Key::Down, Key::Right, Key::Right, Key::Down] {
        h.press_key(key, Modifiers::NONE).unwrap();
    }
    assert_eq!(h.app().state.selected.as_deref(), Some("folder-0001/file-0001"));
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert_eq!(
        h.app().state.selected.as_deref(),
        Some("folder-0001"),
        "Left on a leaf goes to its parent"
    );
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    assert!(
        !h.app().state.expanded.contains("folder-0001"),
        "Left on an open folder closes it"
    );
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.selected.as_deref(), Some("folder-0999"));
    let tree = h.tree().unwrap();
    assert!(node(&tree, "files-row-999").state.selected);
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened.as_deref(), Some("folder-0999"));
    h.assert_clean();
}

#[test]
fn a_double_click_on_a_label_activates_and_the_wheel_away_from_the_selection_shows_rows() {
    let mut h = harness();
    let label = node(&h.tree().unwrap(), "files-row-3-label").rect;
    h.click_times(Selector::Point(label.x + 5.0, label.y + 5.0), 2).unwrap();
    assert_eq!(h.app().opened.as_deref(), Some("folder-0003"));
    assert_eq!(h.app().openings, 1);
    h.click_times(Selector::Point(label.x + 5.0, label.y + 5.0), 3).unwrap();
    assert_eq!(h.app().openings, 2, "the third press opens nothing again");
    let body = node(&h.tree().unwrap(), "files").rect;
    h.scroll_at(body.x + 30.0, body.y + 30.0, 0.0, 4_000.0).unwrap();
    let tree = h.tree().unwrap();
    let on_screen = tree
        .nodes
        .iter()
        .filter(|n| n.role == zelazo_ir::Role::TreeItem)
        .filter(|n| n.rect.y >= body.y - 24.0 && n.rect.y < body.bottom())
        .count();
    assert!(on_screen >= 7, "{on_screen} rows on screen after the wheel");
}

#[test]
fn the_mark_of_a_row_far_down_the_tree_expands_that_row() {
    let mut h = harness();
    let body = node(&h.tree().unwrap(), "files").rect;
    h.scroll_at(body.x + 30.0, body.y + 30.0, 0.0, 12_000.0).unwrap();
    let tree = h.tree().unwrap();
    let row = tree
        .nodes
        .iter()
        .filter(|n| n.role == zelazo_ir::Role::TreeItem && n.rect.y >= body.y + 20.0)
        .find_map(|n| n.key.as_str().strip_prefix("files-row-")?.parse::<usize>().ok())
        .expect("a row on screen");
    assert!(row > 400, "row {row} after the wheel");
    let mark = node(&tree, &format!("files-row-{row}-mark")).rect;
    h.click(Selector::Point(mark.x + 4.0, mark.y + 4.0)).unwrap();
    assert!(
        h.app().state.expanded.contains(&format!("folder-{row:04}")),
        "row {row}"
    );
    assert_eq!(h.app().rows.len(), 2000);
    h.assert_clean();
}

#[test]
fn a_tab_reaches_the_tree_once_not_every_row() {
    let mut h = harness();
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_eq!(
        h.runtime().ui().focus.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("files")
    );
    h.press_key(Key::Tab, Modifiers::NONE).unwrap();
    assert_ne!(
        h.runtime()
            .ui()
            .focus
            .as_ref()
            .map(zelazo_ir::NodeKey::as_str)
            .filter(|k| k.starts_with("files-row")),
        Some("files-row-0")
    );
}

#[test]
fn the_pointer_over_the_tree_lights_the_row_and_not_the_frame() {
    use zelazo_scene::{Op, Part};

    let frame_fill = |h: &mut Harness<Browser>| {
        let (list, _) = h.display_list().expect("a display list");
        list.commands
            .iter()
            .find_map(|command| match command.op {
                Op::Fill { color, .. } if command.key.as_str() == "files" && command.part == Part::Fill => Some(color),
                _ => None,
            })
            .expect("the frame has a fill")
    };
    let mut h = harness();
    let before = frame_fill(&mut h);
    let row = node(&h.tree().unwrap(), "files-row-1").rect;
    h.hover(Selector::Point(row.x + 40.0, row.y + 4.0)).unwrap();
    assert_eq!(frame_fill(&mut h), before);
}

#[test]
fn letters_go_to_the_row_whose_label_starts_with_them() {
    let mut h = Harness::new(Browser::new()).size(400, 300);
    h.click("files-row-0").unwrap();
    let typed = |h: &mut Harness<Browser>, text: &str| {
        for letter in text.chars() {
            h.key(Key::Char(letter)).unwrap();
        }
        h.app().state.selected.clone()
    };
    assert_eq!(typed(&mut h, "FOLDER-07").as_deref(), Some("folder-0700"));
    h.rect("files-row-700").unwrap();
    h.assert_clean();
    assert_eq!(typed(&mut h, "12").as_deref(), Some("folder-0712"));
    h.advance(2_000);
    assert_eq!(
        typed(&mut h, "f").as_deref(),
        Some("folder-0713"),
        "a new word after a pause"
    );
    assert_eq!(
        typed(&mut h, "zq").as_deref(),
        Some("folder-0713"),
        "nothing of that name"
    );
    h.press_key(Key::Char('f'), Modifiers::CTRL).unwrap();
    assert_eq!(
        h.app().state.selected.as_deref(),
        Some("folder-0713"),
        "a chord is no letter"
    );
}

#[test]
fn a_name_longer_than_its_row_ends_in_an_ellipsis() {
    let mut h = Harness::new(Browser::new()).size(70, 240);
    let row = h.rect("files-row-0").unwrap();
    let label = h.rect("files-row-0-label").unwrap();
    assert!(label.right() <= row.right(), "{label:?} in {row:?}");
    let lints = h.design_lints(&zelazo_test::DesignRules::desktop()).unwrap();
    assert_eq!(lints, [], "a letter cut in two says nothing of the rest");
}
