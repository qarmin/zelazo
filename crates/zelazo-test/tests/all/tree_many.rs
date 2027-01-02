//! A tree where any number of rows can be selected, kept by id while branches open and close.

use zelazo_app::{App, Element, Key, Modifiers, Space, Task, ViewCx};
use zelazo_ir::{Extent, Role};
use zelazo_test::{Explore, Harness, Selector};
use zelazo_widgets::{TreeInput, TreeMenu, TreeOutcome, TreeRow, TreeState, column, flatten_tree, tree_view};

struct Folder(&'static str, Vec<Self>);

struct Browser {
    roots: Vec<Folder>,
    tree: TreeState,
    rows: Vec<TreeRow>,
    opened: Option<String>,
    menu: Option<TreeMenu>,
}

impl Browser {
    fn flatten(&mut self) {
        self.rows = flatten_tree(
            &self.roots,
            |folder| &folder.1,
            |folder| folder.0.to_owned(),
            |folder| folder.0.to_owned(),
            &self.tree.expanded,
        );
    }
}

impl App for Browser {
    type Msg = TreeInput;

    fn update(&mut self, input: TreeInput) -> Task<TreeInput> {
        match self.tree.apply(input, &self.rows) {
            TreeOutcome::Activated(id) => self.opened = Some(id),
            TreeOutcome::Menu(menu) => self.menu = Some(menu),
            TreeOutcome::Changed | TreeOutcome::Dropped(_) => {}
        }
        self.flatten();
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TreeInput> {
        let tree = tree_view(cx, "files", "Files", &self.rows)
            .height(240.0)
            .selected(self.tree.selected_row(&self.rows))
            .selects_many(&self.tree.chosen)
            .reveal_selected(self.tree.reveal)
            .hears_menu(true)
            .build(|input| input);
        column(cx, "page", Space::Md, [tree])
    }
}

const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::CTRL
};

/// Rows with both folders open: 0 docs, 1 cv, 2 plan, 3 music, 4 jazz, 5 rock, 6 notes.
fn harness(expanded: &[&str]) -> Harness<Browser> {
    let leaf = |id| Folder(id, Vec::new());
    let mut browser = Browser {
        roots: vec![
            Folder("docs", vec![leaf("cv"), leaf("plan")]),
            Folder("music", vec![leaf("jazz"), leaf("rock")]),
            leaf("notes"),
        ],
        tree: TreeState {
            expanded: expanded.iter().map(|id| (*id).to_owned()).collect(),
            ..TreeState::default()
        },
        rows: Vec::new(),
        opened: None,
        menu: None,
    };
    browser.flatten();
    Harness::new(browser).size(320, 300)
}

/// The ids chosen, in the order of the rows; those of rows that are not shown last.
fn chosen(h: &Harness<Browser>) -> Vec<&str> {
    let app = h.app();
    let shown = app.rows.iter().map(|row| row.id.as_str());
    let mut ids: Vec<&str> = shown.filter(|id| app.tree.chosen.contains(*id)).collect();
    let hidden = app.tree.chosen.iter().map(String::as_str);
    ids.extend(hidden.filter(|id| !app.rows.iter().any(|row| row.id == *id)));
    ids
}

fn press_mark(h: &mut Harness<Browser>, row: usize) {
    let mark = h.rect(&*format!("files-row-{row}-mark")).expect("the row is built");
    h.click(Selector::Point(mark.x + 4.0, mark.y + 4.0))
        .expect("the mark is in view");
}

#[test]
fn presses_select_one_row_a_range_or_change_one() {
    let mut h = harness(&["docs", "music"]);
    h.click("files-row-1").unwrap();
    h.click_with("files-row-4", Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), ["cv", "plan", "music", "jazz"]);
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), ["cv", "music", "jazz"]);
    h.click_with("files-row-5", Modifiers::CTRL).unwrap();
    h.click_with("files-row-6", CTRL_SHIFT).unwrap();
    assert_eq!(chosen(&h), ["cv", "music", "jazz", "rock", "notes"]);
    let tree = h.tree().unwrap();
    let selected = tree.nodes.iter().filter(|node| node.state.selected).count();
    assert_eq!(selected, 5);
    let holder = tree.nodes.iter().find(|node| node.role == Role::Tree).unwrap();
    assert_eq!(
        holder.state.extent.as_deref(),
        Some(&Extent::Items { count: 7, many: true })
    );
    h.click("files-row-0-label").unwrap();
    assert_eq!(chosen(&h), ["docs"]);
    h.assert_clean();
}

#[test]
fn keys_grow_a_range_move_the_cursor_alone_and_open_branches() {
    let mut h = harness(&["docs"]);
    h.click("files-row-1").unwrap();
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), ["cv", "plan", "music"]);
    h.press_key(Key::Right, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), ["cv", "plan", "music"], "opened, still selected");
    assert_eq!(h.app().rows.len(), 7);
    h.press_key(Key::End, Modifiers::CTRL).unwrap();
    assert_eq!(h.app().tree.selected.as_deref(), Some("notes"));
    assert_eq!(chosen(&h), ["cv", "plan", "music"], "only the cursor moved");
    let tree = h.tree().unwrap();
    let current = tree.nodes.iter().find(|node| node.state.current).unwrap();
    assert_eq!(current.key.as_str(), "files-row-6");
    h.press_key(Key::Space, Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), ["cv", "plan", "music", "notes"]);
    h.press_key(Key::Home, Modifiers::CTRL).unwrap();
    h.press_key(Key::Space, Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), ["docs"], "Space selects a branch, it does not close it");
    assert_eq!(h.app().rows.len(), 7);
    h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h).len(), 7);
    h.press_key(Key::Char('A'), CTRL_SHIFT).unwrap();
    assert!(chosen(&h).is_empty());
    h.press_key(Key::Char('n'), Modifiers::NONE).unwrap();
    assert_eq!(chosen(&h), ["notes"], "a letter goes to a row and selects it alone");
    h.press_key(Key::Enter, Modifiers::NONE).unwrap();
    assert_eq!(h.app().opened.as_deref(), Some("notes"));
    h.assert_clean();
}

#[test]
fn a_selection_keeps_its_rows_while_a_branch_above_opens_and_loses_those_that_disappear() {
    let mut h = harness(&["music"]);
    h.click("files-row-2").unwrap();
    h.click_with("files-row-4", Modifiers::CTRL).unwrap();
    assert_eq!(chosen(&h), ["jazz", "notes"]);
    press_mark(&mut h, 0);
    assert_eq!(chosen(&h), ["jazz", "notes"]);
    h.click_with("files-row-5", Modifiers::SHIFT).unwrap();
    assert_eq!(
        chosen(&h),
        ["rock", "notes"],
        "the range starts at the same row as before"
    );

    press_mark(&mut h, 3);
    assert_eq!(chosen(&h), ["notes"], "rock is out of sight");
    assert_eq!(
        h.app().tree.selected.as_deref(),
        Some("music"),
        "the keys go on from the branch"
    );
    press_mark(&mut h, 3);
    assert_eq!(chosen(&h), ["notes"]);

    h.click("files-row-1").unwrap();
    press_mark(&mut h, 0);
    assert_eq!(chosen(&h), ["docs"], "the only one gone: its branch stands for it");
    h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
    assert_eq!(chosen(&h), ["docs", "music"], "and a range starts there");
    h.assert_clean();
}

#[test]
fn a_double_click_opens_a_row_and_a_second_press_with_ctrl_takes_it_out() {
    let mut h = harness(&[]);
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    h.click_with("files-row-2", Modifiers::CTRL).unwrap();
    assert_eq!((h.app().opened.as_deref(), chosen(&h)), (None, vec![]));
    h.double_click("files-row-1-label").unwrap();
    assert_eq!((h.app().opened.as_deref(), chosen(&h)), (Some("music"), vec!["music"]));
}

#[test]
fn random_input_finds_no_problem() {
    for seed in 1..=2_u64 {
        let report = harness(&["docs"]).explore(&Explore::new(seed).steps(150)).unwrap();
        assert!(report.passed(), "{}", report.summary());
        assert_eq!(harness(&["docs"]).monkey(seed, 200), Ok(()));
    }
}

#[test]
fn a_menu_selects_the_row_it_is_on_and_keeps_a_selection_it_is_in() {
    let mut h = harness(&["docs"]);
    let row = |h: &Harness<Browser>| h.app().menu.and_then(|menu| menu.row);
    h.context_click("files-row-1").unwrap();
    assert_eq!((row(&h), chosen(&h)), (Some(1), vec!["cv"]));
    h.click_with("files-row-3", Modifiers::SHIFT).unwrap();
    h.context_click("files-row-2").unwrap();
    assert_eq!((row(&h), chosen(&h)), (Some(2), vec!["cv", "plan", "music"]));
    let menu = h.app().menu.expect("a menu");
    let at = h.rect("files-row-2").unwrap();
    assert!(menu.y > at.y && menu.y < at.bottom(), "{menu:?} not on {at:?}");
    h.context_click("files-row-0").unwrap();
    assert_eq!(chosen(&h), ["docs"]);
    h.press_key(Key::ContextMenu, Modifiers::NONE).unwrap();
    assert_eq!(row(&h), Some(0), "the key asks for the one of the selected row");
    let tree = h.rect("files").unwrap();
    h.context_click(Selector::Point(tree.x + 20.0, tree.bottom() - 10.0))
        .unwrap();
    assert_eq!((row(&h), chosen(&h)), (None, vec!["docs"]));
    h.assert_clean();
}
