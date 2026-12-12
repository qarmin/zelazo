//! The stock controls take their sizes from the theme: a touch theme makes them 48 px targets.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_theme::{Theme, load};
use zelazo_widgets::{
    DropdownState, SpinBoxState, TableColumn, TableInput, TreeInput, TreeRow, button, checkbox, column, dropdown,
    radio, select_list, spin_box, switch, table, tabs, text_input, tree_view,
};

const TOUCH: &str = r#"
format = 1
name = "touch"
extends = "light"

[space]
control_height = 48
control_padding_y = 12
mark = 24
switch_width = 52
switch_height = 32
switch_thumb = 24
"#;

struct Controls;

impl App for Controls {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let spin = SpinBoxState {
            value: 3,
            text: "3".to_owned(),
        };
        column(
            cx,
            "page",
            Space::Sm,
            [
                button(cx, "go", "Go").on_press(()),
                checkbox(cx, "check", "Check", true).on_toggle(|_| ()),
                switch(cx, "switch", "Switch", true).on_toggle(|_| ()),
                radio(cx, "radio", "Radio", true).on_select(()),
                text_input(cx, "field", "Field", "text").build(),
                spin_box(cx, "spin", "Spin", &spin, 0..=10).build(|_| ()),
                select_list(cx, "list", "List", ["a", "b"], Some(0)).build(),
                tabs(cx, "tabs", ["A", "B"], 0).on_select(Element::container("body"), |_| ()),
                dropdown(
                    cx,
                    "size",
                    "Size",
                    &["S".to_owned()],
                    DropdownState::default(),
                    120.0,
                    |_| (),
                ),
            ],
        )
    }
}

fn sizes(theme: Theme) -> Vec<(f32, f32)> {
    let mut h = Harness::new(Controls).size(400, 900).theme(theme);
    [
        "go",
        "check-box",
        "switch-track",
        "switch-thumb",
        "radio-circle",
        "field",
        "spin-down",
        "list-0",
        "tabs-tab-0",
        "size-trigger",
    ]
    .map(|key| {
        let rect = h.rect(key).unwrap_or_else(|error| panic!("{key}: {error:?}"));
        (rect.width, rect.height)
    })
    .to_vec()
}

#[test]
fn a_touch_theme_makes_every_stock_control_a_48_px_target() {
    let touch = sizes(load(TOUCH).unwrap().theme);
    let [go, mark, track, thumb, circle, field, step, row, tab, trigger] = touch[..] else {
        panic!("{touch:?}")
    };
    for (name, (_, height)) in [
        ("button", go),
        ("field", field),
        ("row", row),
        ("tab", tab),
        ("dropdown", trigger),
    ] {
        assert_eq!(height, 48.0, "{name}");
    }
    assert_eq!(step, (48.0, 48.0), "a spin box step button is as wide as it is high");
    assert_eq!(mark, (24.0, 24.0));
    assert_eq!(circle, (24.0, 24.0));
    assert_eq!(track, (52.0, 32.0));
    assert_eq!(thumb, (24.0, 24.0));

    let stock = sizes(Theme::light());
    assert_eq!(stock[0].1, 32.0);
    assert_eq!(stock[1], (18.0, 18.0));
    assert_eq!(stock[2], (36.0, 20.0));
    assert_eq!(stock[6], (32.0, 32.0));
}

const TOUCH_ROWS: &str = r#"
format = 1
name = "touch rows"
extends = "light"

[space]
table_row = 48
table_header = 40
tree_row = 44
tree_indent = 28
"#;

#[derive(Clone, Debug)]
enum Picked {
    Table(TableInput),
    Tree(TreeInput),
}

#[derive(Default)]
struct Rows {
    row_height: Option<f32>,
    table: Option<usize>,
    tree: Option<usize>,
}

impl App for Rows {
    type Msg = Picked;

    fn update(&mut self, msg: Picked) -> Task<Picked> {
        match msg {
            Picked::Table(TableInput::Select { row, .. }) => self.table = Some(row),
            Picked::Tree(TreeInput::Select(row)) => self.tree = Some(row),
            Picked::Table(_) | Picked::Tree(_) => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Picked> {
        let columns = [TableColumn::new("name", "Name", 200.0)];
        let mut grid = table(cx, "grid", "Grid", &columns, 20, 300.0).selected(self.table);
        let rows: Vec<TreeRow> = (0..20)
            .map(|index| TreeRow {
                id: index.to_string(),
                label: format!("row {index}"),
                depth: index % 2,
                has_children: false,
                expanded: false,
            })
            .collect();
        let mut tree = tree_view(cx, "tree", "Tree", &rows, 300.0).selected(self.tree);
        if let Some(height) = self.row_height {
            grid = grid.row_height(height);
            tree = tree.row_height(height);
        }
        column(
            cx,
            "page",
            Space::Sm,
            [
                grid.build(|row, _| format!("cell {row}"), Picked::Table),
                tree.build(Picked::Tree),
            ],
        )
    }
}

fn press_row_two(h: &mut Harness<Rows>, row: &str) {
    let rect = h.rect(row).unwrap_or_else(|error| panic!("{row}: {error:?}"));
    if let Err(error) = h.click(Selector::Point(rect.x + 20.0, rect.y + rect.height / 2.0)) {
        panic!("{row}: {error:?}");
    }
}

#[test]
fn table_and_tree_rows_take_the_theme_height_and_a_press_lands_on_the_row_drawn_there() {
    let mut h = Harness::new(Rows::default())
        .size(400, 700)
        .theme(load(TOUCH_ROWS).unwrap().theme);
    assert_eq!(h.rect("grid-header").unwrap().height, 40.0);
    assert_eq!(h.rect("grid-row-2").unwrap().height, 48.0);
    assert_eq!(h.rect("tree-row-2").unwrap().height, 44.0);
    let indent = h.rect("tree-row-1-label").unwrap().x - h.rect("tree-row-0-label").unwrap().x;
    assert_eq!(indent, 28.0);
    press_row_two(&mut h, "grid-row-2");
    press_row_two(&mut h, "tree-row-2");
    assert_eq!((h.app().table, h.app().tree), (Some(2), Some(2)));
    h.assert_clean();
}

#[test]
fn a_row_height_given_to_one_table_or_tree_wins_over_the_theme() {
    let app = Rows {
        row_height: Some(60.0),
        ..Rows::default()
    };
    let mut h = Harness::new(app).size(400, 700).theme(load(TOUCH_ROWS).unwrap().theme);
    assert_eq!(h.rect("grid-row-2").unwrap().height, 60.0);
    assert_eq!(h.rect("tree-row-2").unwrap().height, 60.0);
    press_row_two(&mut h, "grid-row-2");
    press_row_two(&mut h, "tree-row-2");
    assert_eq!((h.app().table, h.app().tree), (Some(2), Some(2)));
    h.assert_clean();
}
