use std::ops::Range;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{NodeMark, WritingDirection};
use zelazo_test::{Harness, TreeDump};
use zelazo_widgets::{column, label, virtual_grid};

const COUNT: usize = 10_000;

#[derive(Clone, Debug)]
enum Msg {
    Visible(Range<usize>),
    Reveal(usize),
    Picked(Option<usize>),
}

#[derive(Default)]
struct Wall {
    seen: Vec<Range<usize>>,
    request: u64,
    target: usize,
    /// How many cells the grid has fewer than `COUNT`.
    missing: usize,
    picked: Option<usize>,
    from_right: bool,
    fixed: bool,
}

impl App for Wall {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Picked(cell) => self.picked = cell,
            Msg::Visible(rows) => self.seen.push(rows),
            Msg::Reveal(index) => {
                self.request += 1;
                self.target = index;
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let direction = if self.from_right {
            WritingDirection::Rtl
        } else {
            WritingDirection::Ltr
        };
        cx.directed(direction, |cx| {
            let grid = virtual_grid(cx, "wall", "Wall", COUNT - self.missing, 100.0, 50.0)
                .scroll_to_item(self.request, self.target);
            let grid = if self.fixed { grid.fixed_width() } else { grid };
            let cells = grid.cells();
            let grid = grid
                .build(|i| label(&format!("name{i}"), format!("File {i}")))
                .on_visible(Msg::Visible);
            let wall = column(cx, "page", Space::Md, [grid]);
            wall.on_pointer_down(move |press| Msg::Picked(cells.at(press.x, press.y)))
        })
    }
}

fn cells(tree: &TreeDump) -> Vec<usize> {
    tree.nodes
        .iter()
        .filter_map(|n| n.key.as_str().strip_prefix("wall-cell-")?.parse().ok())
        .collect()
}

#[test]
fn a_grid_fits_as_many_columns_as_the_width_holds_and_builds_only_the_cells_in_view() {
    let mut h = Harness::new(Wall::default()).size(430, 300);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let shown = cells(&tree);
    assert!(shown.len() < 80, "{} cells", shown.len());
    let first = h.rect("wall-cell-0").unwrap();
    let second = h.rect("wall-cell-1").unwrap();
    assert_eq!(first.y, second.y);
    assert!((second.x - first.x - first.width).abs() < 0.01);
    assert!(first.width >= 100.0 && first.width < 110.0, "{}", first.width);
    assert_eq!(
        h.rect("wall-cell-3").unwrap().y,
        first.y,
        "four columns of at least 100 px in 428 px"
    );
    assert!(h.rect("wall-cell-4").unwrap().y > first.y);
    let last = h.app().seen.last().cloned().unwrap();
    assert_eq!(last.start, 0);
    assert!(last.end >= 20 && last.end <= 32, "{last:?}");
}

#[test]
fn scroll_to_item_brings_a_far_cell_into_view_and_the_range_follows() {
    let mut h = Harness::new(Wall::default()).size(430, 300);
    h.tree().unwrap();
    h.runtime_mut().send(Msg::Reveal(5000));
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert!(cells(&tree).contains(&5000), "{:?}", cells(&tree));
    let rect = h.rect("wall-cell-5000").unwrap();
    assert!(rect.y >= 0.0 && rect.y + rect.height <= 300.0, "{rect:?}");
    let last = h.app().seen.last().cloned().unwrap();
    assert!(last.contains(&5000), "{last:?}");
}

#[test]
fn a_grid_that_opens_at_a_cell_shows_it_whatever_the_number_of_columns() {
    let mut h = Harness::new(Wall {
        request: 1,
        target: 5000,
        ..Wall::default()
    })
    .size(430, 300);
    let rect = h.rect("wall-cell-5000").unwrap();
    assert!(rect.y >= 0.0 && rect.bottom() <= 300.0, "{rect:?}");
    let last = h.app().seen.last().cloned().unwrap();
    assert!(last.contains(&5000), "{last:?}");
    let mut later = Harness::new(Wall::default()).size(430, 300);
    later.tree().unwrap();
    later.send(Msg::Reveal(5000));
    assert_eq!(rect, later.rect("wall-cell-5000").unwrap(), "the least that shows it");
}

#[test]
fn a_new_size_does_not_go_back_to_a_cell_the_user_scrolled_away_from() {
    let mut h = Harness::new(Wall::default()).size(430, 300);
    h.tree().unwrap();
    h.send(Msg::Reveal(5000));
    h.tree().unwrap();
    h.scroll("wall", 0.0, -20_000.0).unwrap();
    let before = cells(&h.tree().unwrap());
    assert!(!before.contains(&5000));
    h.resize(430, 280);
    let after = cells(&h.tree().unwrap());
    assert_eq!(before.first(), after.first(), "{after:?}");
}

#[test]
fn the_cells_in_view_stay_there_when_the_window_changes_the_number_of_columns() {
    let mut h = Harness::new(Wall::default()).size(430, 300);
    h.tree().unwrap();
    h.scroll("wall", 0.0, 20_000.0).unwrap();
    let before = cells(&h.tree().unwrap());
    let middle = before[before.len() / 2];
    for width in [640, 330, 900, 430] {
        h.resize(width, 300);
        let now = cells(&h.tree().unwrap());
        assert!(now.contains(&middle), "{middle} at {width}: {now:?}");
    }
    assert_eq!(cells(&h.tree().unwrap()), before, "back at the first width");
}

#[test]
fn a_last_row_that_is_not_full_keeps_its_cells_in_their_columns() {
    let mut h = Harness::new(Wall {
        missing: COUNT - 6,
        ..Wall::default()
    })
    .size(430, 300);
    for (above, below) in [(0, 4), (1, 5)] {
        let mut cell = |index: usize| h.rect(format!("wall-cell-{index}").as_str()).unwrap();
        let (above, below) = (cell(above), cell(below));
        assert_eq!((below.x, below.width), (above.x, above.width));
    }
}

#[test]
fn the_cell_under_a_press_is_the_one_drawn_there_from_either_side_and_after_scrolling() {
    for (from_right, fixed) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut h = Harness::new(Wall {
            missing: COUNT - 42,
            from_right,
            fixed,
            ..Wall::default()
        })
        .size(430, 300);
        let (first, second) = (h.rect("wall-cell-0").unwrap(), h.rect("wall-cell-1").unwrap());
        assert_eq!(first.x > second.x, from_right);
        let mut pressed = 0;
        for target in [0, 41] {
            h.send(Msg::Reveal(target));
            for index in cells(&h.tree().unwrap()) {
                let cell = h.rect(format!("wall-cell-{index}").as_str()).ok();
                let Some(cell) = cell.filter(|cell| cell.y >= 1.0 && cell.bottom() <= 299.0) else {
                    continue;
                };
                pressed += 1;
                // Clear of the scroll bar over the last column.
                for x in [cell.x + 12.0, cell.right() - 12.0] {
                    h.click((x, cell.center().y)).unwrap();
                    assert_eq!(h.app().picked, Some(index), "at {x} in {cell:?}");
                }
            }
        }
        assert!(pressed >= 38, "{pressed} cells");
        let last = h.rect("wall-cell-41").unwrap();
        let after = if from_right { last.x - 20.0 } else { last.right() + 20.0 };
        h.click((after, last.center().y)).unwrap();
        assert_eq!(h.app().picked, None, "past the last cell");
    }
}

#[test]
fn cells_of_a_fixed_width_keep_it_and_leave_the_rest_of_the_row_empty() {
    let mut h = Harness::new(Wall {
        fixed: true,
        ..Wall::default()
    });
    for (width, columns) in [(430, 4), (480, 4), (520, 5)] {
        h.resize(width, 300);
        let (first, last) = (
            h.rect("wall-cell-0").unwrap(),
            h.rect(format!("wall-cell-{}", columns - 1).as_str()).unwrap(),
        );
        assert_eq!((first.width, last.width), (100.0, 100.0));
        assert_eq!(last.y, first.y, "{columns} columns in {width}");
        assert_eq!(last.x - first.x, 100.0 * (columns - 1) as f32);
        assert!(h.rect(format!("wall-cell-{columns}").as_str()).unwrap().y > first.y);
    }
    h.assert_clean();
}

struct WideNames;

impl App for WideNames {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        virtual_grid(cx, "wall", "Wall", 20, 60.0, 30.0)
            .fixed_width()
            .build(|i| {
                label(&format!("name{i}"), "Incomprehensibilities").map_node(|mut node| {
                    node.layout.shrink = 0.0;
                    node.marks.insert(NodeMark::Overhangs);
                    node
                })
            })
    }
}

#[test]
fn content_wider_than_its_cell_pushes_no_cell_out_of_the_row() {
    let mut h = Harness::new(WideNames).size(300, 200);
    for (index, x) in [(0, 0.0), (1, 60.0), (3, 180.0)] {
        let cell = h.rect(format!("wall-cell-{index}").as_str()).unwrap();
        assert_eq!((cell.x - h.rect("wall-cell-0").unwrap().x, cell.width), (x, 60.0));
    }
}
