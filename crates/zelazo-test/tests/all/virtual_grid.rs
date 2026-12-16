use std::ops::Range;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Harness, TreeDump};
use zelazo_widgets::{column, label, virtual_grid};

const COUNT: usize = 10_000;

#[derive(Clone, Debug)]
enum Msg {
    Visible(Range<usize>),
    Reveal(usize),
}

#[derive(Default)]
struct Wall {
    seen: Vec<Range<usize>>,
    request: u64,
    target: usize,
}

impl App for Wall {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Visible(rows) => self.seen.push(rows),
            Msg::Reveal(index) => {
                self.request += 1;
                self.target = index;
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let grid = virtual_grid(cx, "wall", "Wall", COUNT, 100.0, 50.0)
            .scroll_to_item(self.request, self.target)
            .build(|i| label(&format!("name{i}"), format!("File {i}")))
            .on_visible(Msg::Visible);
        column(cx, "page", Space::Md, [grid])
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
