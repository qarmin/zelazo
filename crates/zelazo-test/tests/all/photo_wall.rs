//! A photo wall made of the widgets a file manager needs together (closable tab bar, virtual grid with a keyboard
//! selection, rubber band, rows in view told to the application, window title): explored and shaken with random input.

use std::ops::Range;

use zelazo_app::{App, DragMove, Element, Key, PointerPress, ScrollOffset, Space, Task, ViewCx};
use zelazo_behavior::GridSelection;
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{Explore, Harness};
use zelazo_widgets::{Band, column, label, scrolled_band, tabs, virtual_grid};

const COUNT: usize = 500;

#[derive(Clone, Debug)]
enum Msg {
    Tab(usize),
    CloseTab(usize),
    Key(Key),
    Pick(usize),
    Visible(Range<usize>),
    Down(PointerPress, ScrollOffset),
    Moved(DragMove, ScrollOffset),
    Up(DragMove, ScrollOffset),
}

struct Wall {
    folders: Vec<&'static str>,
    current: usize,
    selection: GridSelection,
    reveal: u64,
    visible: Range<usize>,
    band: Option<Band>,
    loaded: usize,
}

impl Wall {
    fn new() -> Self {
        Self {
            folders: vec!["Holiday", "Work", "Family"],
            current: 0,
            selection: GridSelection::new(COUNT, 4, None),
            reveal: 0,
            visible: 0..0,
            band: None,
            loaded: 0,
        }
    }
}

impl App for Wall {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tab(index) => self.current = index,
            Msg::CloseTab(index) => {
                self.folders.remove(index);
                self.current = self.current.min(self.folders.len().saturating_sub(1));
            }
            Msg::Pick(index) => {
                self.selection.select(index);
            }
            Msg::Key(key) => {
                let moved = match key {
                    Key::Left => self.selection.left(),
                    Key::Right => self.selection.right(),
                    Key::Up => self.selection.up(),
                    Key::Down => self.selection.down(),
                    Key::PageDown => self.selection.page_down(3),
                    Key::PageUp => self.selection.page_up(3),
                    Key::Home => self.selection.first(),
                    Key::End => self.selection.last(),
                    _ => false,
                };
                if moved {
                    self.reveal += 1;
                }
            }
            Msg::Visible(rows) => {
                self.visible = rows.clone();
                return Task::stream(move |sender| {
                    sender.send(Msg::Pick(rows.start));
                    Msg::Tab(0)
                });
            }
            Msg::Down(press, scroll) => self.band = Some(Band::begin(press, scroll)),
            Msg::Moved(drag, scroll) => {
                if let Some(band) = &mut self.band {
                    band.moved(drag, scroll);
                }
            }
            Msg::Up(drop, scroll) => {
                if let Some(mut band) = self.band.take() {
                    band.end(drop, scroll);
                    self.loaded += 1;
                }
            }
        }
        Task::set_title(format!(
            "{} - {}",
            self.folders.get(self.current).copied().unwrap_or("none"),
            self.loaded
        ))
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let bar = tabs(cx, "folders", self.folders.clone(), self.current).closable_bar(Msg::Tab, Msg::CloseTab);
        let grid = virtual_grid(cx, "wall", "Photos", COUNT, 90.0, 60.0)
            .scroll_to_item(self.reveal, self.selection.selected().unwrap_or(0));
        let selected = self.selection.selected();
        let grid = grid
            .build(|i| {
                label(&format!("photo-{i}"), format!("IMG {i}")).map_node(|mut node| {
                    node.state.selected = selected == Some(i);
                    node
                })
            })
            .on_visible(Msg::Visible);
        let scroll = cx.scroll("wall");
        let wrapper = Element::container("wall-box")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(300.0),
                },
                ..LayoutStyle::default()
            })
            .child(grid)
            .with_children(self.band.iter().map(|band| scrolled_band(cx, "band", band, "wall")))
            .on_pointer_down(move |press| Msg::Down(press, scroll))
            .on_drag(move |drag| Msg::Moved(drag, scroll))
            .on_drop(move |drop| Msg::Up(drop, scroll))
            .on_key(|key, _| {
                matches!(
                    key,
                    Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End
                )
                .then_some(Msg::Key(key))
            })
            .drag_scrolls_at_edges();
        column(cx, "page", Space::Md, [bar, wrapper])
    }
}

#[test]
fn a_band_held_under_the_wall_scrolls_it_and_keeps_its_start() {
    let mut h = Harness::new(Wall::new()).size(600, 480);
    let wall = h.rect("wall").unwrap();
    let (x, y) = (wall.x + 60.0, wall.y + 50.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 100.0, wall.bottom() + 20.0).unwrap();
    let start = h.app().band.unwrap().from;
    h.advance(1_000);
    h.frame().unwrap();
    let scrolled = h.runtime().ui().scroll[&"wall".into()].y;
    assert!(scrolled > 100.0, "{scrolled}");
    let band = h.app().band.unwrap();
    assert_eq!(band.from, start);
    let (_, _, _, height) = band.rect();
    assert!((height - scrolled - 270.0).abs() < 1.0, "{height} after {scrolled}");
    let drawn = h.rect("band").unwrap();
    assert!(
        drawn.y >= wall.y && drawn.bottom() <= wall.bottom() + 0.5,
        "{drawn:?} in {wall:?}"
    );
    h.assert_clean();
}

#[test]
fn exploring_the_photo_wall_finds_no_problem() {
    for seed in 1..=2_u64 {
        let mut h = Harness::new(Wall::new()).size(600, 480);
        let report = h.explore(&Explore::new(seed).steps(150)).unwrap();
        assert!(report.passed(), "{}", report.summary());
    }
}

#[test]
fn random_input_on_the_photo_wall_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=2_u64 {
        let mut h = Harness::new(Wall::new()).size(600, 480);
        assert_eq!(h.monkey(seed, 200), Ok(()));
    }
}
