//! A list whose rows all get another height (the user's text got larger) goes on with the row it showed first.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_theme::TextScale;
use zelazo_widgets::{
    ListState, RowHeights, TableColumn, TableState, TreeRow, code_editor, column, label, table, tree_view,
    virtual_grid, virtual_list,
};

const COUNT: usize = 200;
const HEIGHT: f32 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Rows,
    Heights,
    Many,
    Grid,
    Tree,
    Table,
    Code,
    AtEnd,
}

struct Page {
    shown: Shown,
    code: Editor,
    rows: Vec<TreeRow>,
    table: TableState,
}

impl Page {
    fn new(shown: Shown) -> Self {
        let code: Vec<String> = (0..COUNT).map(|line| format!("line {line}")).collect();
        let row = |index: usize| TreeRow {
            id: index.to_string(),
            label: format!("Row {index}"),
            depth: 0,
            has_children: false,
            expanded: false,
        };
        Self {
            shown,
            code: Editor::new(&code.join("\n")),
            rows: (0..COUNT).map(row).collect(),
            table: TableState::new(vec![TableColumn::new("name", "Name", 200.0)]),
        }
    }
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let height = cx.line_box(24.0);
        let text = |row: usize| label(&format!("text-{row}"), format!("Row {row}"));
        let list = virtual_list(cx, "list", "List", COUNT, height).height(HEIGHT);
        let content = match self.shown {
            Shown::Rows => list.build(text),
            Shown::AtEnd => list.keep_at_end(1).build(text),
            Shown::Many => list.build_many(&ListState::default(), text, |_| ()),
            Shown::Heights => {
                let heights = RowHeights::new((0..COUNT).map(|row| if row % 3 == 0 { height * 2.0 } else { height }));
                list.row_heights(&heights).build(text)
            }
            Shown::Grid => virtual_grid(cx, "list", "Grid", COUNT * 2, 190.0, height)
                .height(HEIGHT)
                .build(text),
            Shown::Tree => tree_view(cx, "list", "Tree", &self.rows).height(HEIGHT).build(|_| ()),
            Shown::Table => table(cx, "list", "Table", &self.table.columns, COUNT, HEIGHT)
                .build(|row, _| format!("Row {row}"), |_| ()),
            Shown::Code => code_editor(cx, "list", "Code", &self.code).height(HEIGHT).build(|_| ()),
        };
        column(cx, "page", Space::Md, [content])
    }
}

fn scroller(shown: Shown) -> NodeKey {
    NodeKey::new(if shown == Shown::Table { "list-body" } else { "list" })
}

fn offset(h: &Harness<Page>, shown: Shown) -> f64 {
    h.runtime().ui().scroll.get(&scroller(shown)).map_or(0.0, |at| at.y)
}

/// The first row in view and how far down the list is scrolled, before and after the size of the text goes `from` one `to`
/// another.
fn resized(shown: Shown, scrolled: f32, (from, to): (f32, f32)) -> [(usize, f64); 2] {
    let mut h = Harness::new(Page::new(shown)).size(400, 400);
    h.set_text_scale(TextScale::new(from).expect("a scale"));
    h.frame().expect("a frame");
    h.scroll_at(100.0, 150.0, 0.0, scrolled)
        .expect("a list under the pointer");
    [from, to].map(|scale| {
        h.set_text_scale(TextScale::new(scale).expect("a scale"));
        h.frame().expect("a frame");
        h.assert_clean();
        let top = h.rect(scroller(shown).as_str()).expect("the list").y;
        let row = if shown == Shown::Code { "line" } else { "row" };
        let mut bottom = |index: usize| {
            h.rect(format!("list-{row}-{index}").as_str())
                .map(zelazo_layout::Rect::bottom)
        };
        let first = (0..COUNT).find(|&index| bottom(index).is_ok_and(|bottom| bottom > top + 1.0));
        (first.expect("a row in view"), offset(&h, shown))
    })
}

#[test]
fn the_row_at_the_top_stays_there_when_the_size_of_the_text_changes() {
    use Shown::{Code, Grid, Heights, Many, Rows, Table, Tree};
    for shown in [Rows, Many, Heights, Grid, Tree, Table, Code] {
        for sizes in [(1.0, 1.5), (1.5, 1.0)] {
            let [before, after] = resized(shown, 960.0, sizes);
            assert!(before.0 > 10, "{shown:?} {before:?}");
            assert_eq!(before.0, after.0, "{shown:?} {sizes:?}");
            assert_ne!(before.1, after.1, "{shown:?} {sizes:?}");
        }
        assert_eq!(resized(shown, 0.0, (1.0, 1.5)), [(0, 0.0); 2], "{shown:?}");
    }
}

#[test]
fn a_list_at_its_end_does_not_go_past_it() {
    let end = |row: f64| COUNT as f64 * row - f64::from(HEIGHT - 2.0);
    let [large, small] = resized(Shown::Rows, 1e6, (1.5, 1.0));
    assert_eq!(large.1, end(34.0));
    assert_eq!(small.1, end(24.0));
    let [small, large] = resized(Shown::AtEnd, 0.0, (1.0, 1.5));
    assert_eq!((small.1, large.1), (end(24.0), end(34.0)));
}
