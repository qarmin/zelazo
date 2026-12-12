use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::{Harness, Raster, TreeDump};
use zelazo_widgets::{column, label, virtual_list};

const ROWS: usize = 1_000_000;
const ROW_HEIGHT: f32 = 20.0;
const HEIGHT: f32 = 200.0;

#[derive(Clone, Debug)]
enum Msg {}

struct Log;

impl App for Log {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {}
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "log", "Log", ROWS, ROW_HEIGHT)
            .height(HEIGHT)
            .build(|i| label(&format!("text{i}"), format!("Row {i}")));
        column(cx, "page", Space::Md, [list])
    }
}

fn rows(tree: &TreeDump) -> Vec<(usize, f32)> {
    tree.nodes
        .iter()
        .filter_map(|n| {
            let index = n.key.as_str().strip_prefix("log-row-")?.parse().ok()?;
            Some((index, n.rect.y))
        })
        .collect()
}

#[test]
fn a_million_rows_scroll_with_only_the_visible_ones_in_the_tree() {
    let mut h = Harness::new(Log).size(300, 240);
    let tree = h.tree().unwrap();
    assert!(tree.nodes.len() < 40, "{} nodes", tree.nodes.len());
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);

    h.scroll("log", 0.0, 500_000.0 * ROW_HEIGHT).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    let shown = rows(&tree);
    let (first, y) = shown.first().copied().unwrap();
    assert_eq!(first, 500_000 - 2);
    assert!(
        shown.iter().any(|&(i, y)| i == 500_000 && (0.0..240.0).contains(&y)),
        "{shown:?}"
    );
    assert!(y < 0.0, "the overscan row starts above the viewport: {y}");
    assert!(tree.nodes.len() < 40);
}

#[test]
fn scrolling_to_the_very_end_shows_the_last_row() {
    let mut h = Harness::new(Log).size(300, 240);
    h.scroll("log", 0.0, f32::MAX / 4.0).unwrap();
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert_eq!(rows(&tree).last().map(|r| r.0), Some(ROWS - 1));
}

struct Huge;

impl App for Huge {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {}
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "log", "Log", 10_000_000, ROW_HEIGHT)
            .height(HEIGHT)
            .build(|i| label(&format!("text{i}"), format!("Row {i}")));
        column(cx, "page", Space::Md, [list])
    }
}

#[test]
fn rows_far_down_a_huge_list_stay_whole_pixels_apart_and_the_wheel_moves_them_exactly() {
    let mut h = Harness::new(Huge).size(300, 240);
    let top = |h: &mut Harness<Huge>| h.rect("log").unwrap().y;
    let list_top = top(&mut h);
    let target = 9_876_543.0 * ROW_HEIGHT + 7.0;
    h.scroll("log", 0.0, target).unwrap();
    let before: Vec<(usize, f32, f32)> = h
        .tree()
        .unwrap()
        .nodes
        .iter()
        .filter_map(|n| {
            Some((
                n.key.as_str().strip_prefix("log-row-")?.parse().ok()?,
                n.rect.y,
                n.rect.height,
            ))
        })
        .collect();
    for &(index, y, height) in &before {
        let expected = list_top + 1.0 + (index as f64 * f64::from(ROW_HEIGHT) - f64::from(target)) as f32;
        assert_eq!((y, height), (expected, ROW_HEIGHT), "row {index}");
    }
    h.scroll("log", 0.0, 40.0).unwrap();
    let after = rows(&h.tree().unwrap());
    let moved: Vec<f32> = after
        .iter()
        .filter_map(|&(i, y)| before.iter().find(|b| b.0 == i).map(|b| b.1 - y))
        .collect();
    assert!(moved.iter().all(|d| d.to_bits() == 40.0_f32.to_bits()), "{moved:?}");
}

/// A list asked once to go to its end, then left alone while it grows.
struct Growing {
    count: usize,
}

impl App for Growing {
    type Msg = usize;

    fn update(&mut self, count: usize) -> Task<usize> {
        self.count = count;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let list = virtual_list(cx, "log", "Log", self.count, ROW_HEIGHT)
            .height(HEIGHT)
            .scroll_to(1, f64::MAX / 4.0)
            .build(|i| label(&format!("text{i}"), format!("Row {i}")));
        column(cx, "page", Space::Md, [list])
    }
}

#[test]
fn an_offset_beyond_the_end_is_stored_clamped_so_growing_content_does_not_move_the_view() {
    let mut h = Harness::new(Growing { count: 100 }).size(300, 240);
    let before = rows(&h.tree().unwrap());
    assert_eq!(before.last().map(|r| r.0), Some(99));
    h.send(10_000);
    let after = rows(&h.tree().unwrap());
    assert_eq!(
        after.iter().find(|r| r.0 == 99).map(|r| r.1),
        before.last().map(|r| r.1),
        "row 99 stays put"
    );
    let stored = h.runtime().ui().scroll.values().next().map(|o| o.y);
    assert_eq!(stored, Some(f64::from(100.0 * ROW_HEIGHT - (HEIGHT - 2.0))));
}

#[test]
fn rows_that_stay_on_screen_keep_their_solved_layout_when_the_list_scrolls() {
    let mut h = Harness::new(Log).size(300, 240).incremental();
    h.scroll("log", 0.0, 100.0 * ROW_HEIGHT).unwrap();
    h.frame().unwrap();
    let mut scrolled = |by: f32| {
        h.scroll("log", 0.0, by).unwrap();
        h.frame().unwrap();
        let stats = h.stats().unwrap();
        (stats.nodes, stats.kept.solved_nodes)
    };
    // Fourteen rows of a row and its label: the rows that stay are placed again, their labels are not solved again.
    let (nodes, solved) = scrolled(3.0 * ROW_HEIGHT);
    assert!(solved <= nodes - 11, "{solved} of {nodes} nodes solved again");
    let (nodes, solved) = scrolled(-2.0 * ROW_HEIGHT);
    assert!(solved <= nodes - 12, "{solved} of {nodes} nodes solved again");
    h.assert_clean();
}

#[test]
fn a_window_that_checks_its_memory_finds_a_scrolled_list_clean() {
    let mut h = Harness::new(Log).size(300, 240);
    h.set_raster(Raster::OnDemand);
    h.check_memory(true);
    for by in [
        100.0 * ROW_HEIGHT,
        3.0 * ROW_HEIGHT,
        -2.0 * ROW_HEIGHT,
        0.5 * ROW_HEIGHT,
    ] {
        h.scroll("log", 0.0, by).unwrap();
        h.frame().unwrap();
    }
    h.assert_clean();
}

/// A list without a height under a heading: it takes the rest of the window.
struct Filling;

impl App for Filling {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {}
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let list = virtual_list(cx, "log", "Log", ROWS, ROW_HEIGHT)
            .overscan(0)
            .build(|i| label(&format!("text{i}"), format!("Row {i}")));
        column(cx, "page", Space::Md, [label("title", "Log"), list])
    }
}

#[test]
fn a_list_without_a_height_fills_its_parent_and_builds_the_rows_its_laid_out_height_shows() {
    let mut h = Harness::new(Filling).size(300, 240);
    let list = h.rect("log").unwrap();
    let page = h.rect("page").unwrap();
    assert_eq!(list.y + list.height, page.y + page.height, "{list:?} in {page:?}");
    let shown = (list.height - 2.0) / ROW_HEIGHT;
    assert_eq!(rows(&h.tree().unwrap()).len(), shown.ceil() as usize);

    h.resize(300, 400);
    let taller = h.rect("log").unwrap();
    assert_eq!(taller.height, list.height + 160.0);
    let tree = h.tree().unwrap();
    assert!(tree.diagnostics.is_empty(), "{:?}", tree.diagnostics);
    assert_eq!(rows(&tree).len(), ((taller.height - 2.0) / ROW_HEIGHT).ceil() as usize);
}
