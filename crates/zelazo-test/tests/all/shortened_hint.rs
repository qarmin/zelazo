//! Texts that a table or a tree has no room for: a hint says the whole of the one the pointer rests on.

use zelazo_app::{App, Element, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_ir::WritingDirection::{self, Ltr, Rtl};
use zelazo_test::{DesignRules, Harness};
use zelazo_widgets::{CellAt, SortOrder, TableColumn, TableInput, label, table, with_tooltip};

const NAME: &str = "a name longer than its column";
const TITLE: &str = "Last time it was modified";

struct Files {
    direction: WritingDirection,
    columns: Vec<TableColumn>,
}

impl App for Files {
    type Msg = TableInput;

    fn update(&mut self, _: TableInput) -> Task<TableInput> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<TableInput> {
        cx.directed(self.direction, |cx| {
            let cell = |row: usize, at: CellAt<'_>| {
                let key = format!("text-{row}-{}", at.key);
                let text = label(&key, if at.index == 0 { NAME } else { "short" }).ellipsis();
                if row == 2 {
                    with_tooltip(cx, &key, text, "of the application")
                } else {
                    Element::container(format!("box-{row}-{}", at.key)).child(text)
                }
            };
            table(cx, "files", "Files", &self.columns, 50, 200.0)
                .sorted(Some((1, SortOrder::Ascending)))
                .build_cells(cell, |input| input)
        })
    }
}

fn harness(direction: WritingDirection) -> Harness<Files> {
    let columns = vec![
        TableColumn::new("name", "Name", 90.0),
        TableColumn::new("modified", TITLE, 100.0),
        TableColumn::new("size", "Size", 90.0),
    ];
    Harness::new(Files { direction, columns }).size(400, 260)
}

fn rest_on(h: &mut Harness<Files>, key: &str) {
    let text = h.rect(key).expect("a text");
    h.hover((text.x + text.width / 2.0, text.y + text.height / 2.0))
        .expect("the pointer moves");
    h.advance(TOOLTIP_DELAY_MS);
}

fn hint(h: &mut Harness<Files>, key: &str) -> Option<String> {
    let tree = h.tree().expect("a frame");
    tree.node(&format!("{key}-tooltip-text"))
        .and_then(|node| node.text.clone())
}

#[test]
fn a_shortened_cell_and_a_shortened_title_say_the_whole_under_the_pointer() {
    for direction in [Ltr, Rtl] {
        let mut h = harness(direction);
        let before = h.rect("text-1-name").unwrap();
        rest_on(&mut h, "text-1-name");
        assert_eq!(hint(&mut h, "text-1-name").as_deref(), Some(NAME));
        assert_eq!(h.rect("text-1-name").unwrap(), before, "the text stays where it was");
        h.advance(5000);
        assert!(hint(&mut h, "text-1-name").is_some(), "it stays with the pointer");
        rest_on(&mut h, "files-title-modified");
        assert_eq!(hint(&mut h, "files-title-modified").as_deref(), Some(TITLE));
        assert_eq!(hint(&mut h, "text-1-name"), None);
        h.assert_clean();
    }
}

#[test]
fn a_text_shown_whole_has_no_hint_and_the_one_of_the_application_stays() {
    let mut h = harness(Ltr);
    rest_on(&mut h, "text-1-modified");
    assert_eq!(hint(&mut h, "text-1-modified"), None);
    rest_on(&mut h, "files-title-name");
    assert_eq!(hint(&mut h, "files-title-name"), None);
    rest_on(&mut h, "text-2-name");
    assert_eq!(hint(&mut h, "text-2-name").as_deref(), Some("of the application"));
    h.assert_clean();
}

#[test]
fn the_lint_for_shortened_texts_knows_the_hint() {
    let mut h = harness(Ltr);
    assert_eq!(h.design_lints(&DesignRules::desktop()).unwrap(), []);
}
