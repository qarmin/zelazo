//! A box that is itself a reversed row or column and scrolls: it opens where its first child is, reaches the last one,
//! and stays as far from the first while its content grows.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, RevealFocus, Role, Size, WritingDirection};
use zelazo_layout::ScrollBarLook;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::fading_edges;

const TILE: f32 = 100.0;
const BOX: f32 = 250.0;
const PADDING: f32 = 10.0;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// `ViewCx::row_direction` in a right-to-left area.
    Row,
    Column,
}

struct Tiles {
    way: Way,
    count: usize,
    sent: Option<(u64, f64)>,
    fades: bool,
    /// A drag comes to rest on a tile.
    snaps: bool,
}

const TILES: Tiles = Tiles {
    way: Way::Row,
    count: 6,
    sent: None,
    fades: false,
    snaps: false,
};

#[derive(Clone, Debug)]
enum Msg {
    Count(usize),
    Send(u64, f64),
}

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

impl App for Tiles {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Count(count) => self.count = count,
            Msg::Send(request, to) => self.sent = Some((request, to)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.directed(WritingDirection::Rtl, |cx| {
            let direction = match self.way {
                Way::Row => cx.row_direction(),
                Way::Column => FlexDirection::ColumnReverse,
            };
            let tiles = (0..self.count).map(|tile| {
                Element::new(format!("tile_{tile}"), Role::Button)
                    .named(format!("Tile {tile}"))
                    .layout(LayoutStyle {
                        size: px(TILE, TILE),
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .on_press(Msg::Count(self.count))
            });
            let mut tiles = Element::container("box")
                .layout(LayoutStyle {
                    direction,
                    size: px(BOX, BOX),
                    padding: Edges::all(PADDING),
                    overflow_x: Overflow::Scroll,
                    overflow_y: Overflow::Scroll,
                    ..LayoutStyle::default()
                })
                .drag_scrolls(self.snaps.then_some(TILE))
                .reveals_focus(RevealFocus::Nearest)
                .with_children(tiles);
            if let Some((request, to)) = self.sent {
                tiles = tiles.scroll_to_point(request, to, to);
            }
            if self.fades {
                fading_edges(cx, tiles, "background")
            } else {
                tiles
            }
        })
    }
}

fn open(tiles: Tiles) -> Harness<Tiles> {
    Harness::new(tiles).size(300, 300)
}

/// How far the tile lies from the start of the box, the way its content runs: `PADDING` for the first one unscrolled.
fn from_start(ui: &mut Harness<Tiles>, tile: usize) -> f32 {
    let tile = ui.rect(format!("tile_{tile}").as_str()).expect("the tile");
    let around = ui.rect("box").expect("the box");
    match ui.app().way {
        Way::Row => around.right() - tile.right(),
        Way::Column => around.bottom() - tile.bottom(),
    }
}

fn wheel(ui: &mut Harness<Tiles>, on: f32) -> bool {
    let (dx, dy) = match ui.app().way {
        Way::Row => (-on, 0.0),
        Way::Column => (0.0, -on),
    };
    ui.scroll_at(100.0, 100.0, dx, dy)
        .expect("a wheel over the box")
        .is_some()
}

#[test]
fn it_opens_at_its_first_child_and_scrolls_to_its_last() {
    for way in [Way::Row, Way::Column] {
        let mut ui = open(Tiles { way, ..TILES });
        assert_eq!(from_start(&mut ui, 0), PADDING);
        assert_eq!(from_start(&mut ui, 1), PADDING + TILE);
        assert!(!wheel(&mut ui, -50.0), "it is at its start");
        assert!(wheel(&mut ui, 60.0));
        assert_eq!(from_start(&mut ui, 0), PADDING - 60.0);
        assert!(wheel(&mut ui, 5000.0));
        assert_eq!(
            from_start(&mut ui, 5),
            BOX - TILE - PADDING,
            "the last one, with the padding after it"
        );
        assert!(!wheel(&mut ui, 50.0));
        assert!(wheel(&mut ui, -5000.0));
        assert_eq!(from_start(&mut ui, 0), PADDING);
    }
}

#[test]
fn what_is_added_at_its_end_moves_nothing() {
    for way in [Way::Row, Way::Column] {
        for scrolled in [0.0, 130.0] {
            let mut ui = open(Tiles { way, ..TILES });
            if scrolled > 0.0 {
                wheel(&mut ui, scrolled);
            }
            for count in [7, 30, 6] {
                ui.send(Msg::Count(count));
                assert_eq!(from_start(&mut ui, 0), PADDING - scrolled, "{count} tiles");
            }
            ui.send(Msg::Count(2));
            assert_eq!(from_start(&mut ui, 0), PADDING, "all of them show");
            ui.send(Msg::Count(0));
            ui.frame().unwrap();
            ui.send(Msg::Count(6));
            assert_eq!(from_start(&mut ui, 0), PADDING);
        }
    }
}

#[test]
fn a_drag_the_bar_the_keyboard_and_the_view_reach_every_child() {
    for way in [Way::Row, Way::Column] {
        let mut ui = open(Tiles { way, ..TILES });
        let to = match way {
            Way::Row => Selector::Point(180.0, 100.0),
            Way::Column => Selector::Point(100.0, 180.0),
        };
        ui.drag(Selector::Point(100.0, 100.0), to).unwrap();
        ui.advance(2000);
        assert!(
            from_start(&mut ui, 0) < 0.0,
            "a drag towards the start brings what comes after"
        );

        let bar = |ui: &mut Harness<Tiles>| {
            let placed = ui.layout().unwrap().get(&"box".into()).unwrap().clone();
            placed.scroll_bars(ScrollBarLook::default())[0]
        };
        wheel(&mut ui, -5000.0);
        let (track, thumb) = (bar(&mut ui).track, bar(&mut ui).thumb);
        let (at_end, first) = match way {
            Way::Row => (
                thumb.right() - track.right(),
                Selector::Point(track.x + 1.0, track.y + 2.0),
            ),
            Way::Column => (
                thumb.bottom() - track.bottom(),
                Selector::Point(track.x + 2.0, track.y + 1.0),
            ),
        };
        assert!(at_end.abs() < 0.01, "the thumb stands where the content starts");
        ui.click(first).unwrap();
        assert_eq!(from_start(&mut ui, 5), BOX - TILE - PADDING);

        ui.focus("tile_0").unwrap();
        assert_eq!(from_start(&mut ui, 0), 0.0, "brought in by the least");
        ui.focus("tile_4").unwrap();
        assert_eq!(from_start(&mut ui, 4), BOX - TILE);

        ui.send(Msg::Send(1, 0.0));
        assert_eq!(from_start(&mut ui, 5), BOX - TILE - PADDING, "zero is the far end");
    }
}

#[test]
fn a_view_that_sends_it_somewhere_at_first_is_obeyed() {
    for way in [Way::Row, Way::Column] {
        let mut ui = open(Tiles {
            way,
            sent: Some((1, 0.0)),
            ..TILES
        });
        assert_eq!(from_start(&mut ui, 5), BOX - TILE - PADDING);
    }
}

#[test]
fn its_edges_fade_where_more_of_it_is_hidden() {
    let mut ui = open(Tiles { fades: true, ..TILES });
    let faded = |ui: &mut Harness<Tiles>| {
        ["box-fade-left", "box-fade-right"].map(|key| ui.layout().unwrap().get(&key.into()).is_some())
    };
    ui.frame().unwrap();
    assert_eq!(faded(&mut ui), [true, false]);
    wheel(&mut ui, 5000.0);
    ui.frame().unwrap();
    assert_eq!(faded(&mut ui), [false, true]);
}

/// Drags towards the start, which brings what comes after, by `by` and lets go; at speed when it takes `ms` at most.
fn drag_on(ui: &mut Harness<Tiles>, by: f32, ms: u64) {
    let to = match ui.app().way {
        Way::Row => Selector::Point(60.0 + by, 60.0),
        Way::Column => Selector::Point(60.0, 60.0 + by),
    };
    ui.flick(Selector::Point(60.0, 60.0), to, ms)
        .expect("a flick over the box");
}

#[test]
fn a_drag_comes_to_rest_on_a_child_counted_from_the_first() {
    for way in [Way::Row, Way::Column] {
        for (by, tiles) in [(30.0, 0.0), (70.0, 1.0), (170.0, 2.0)] {
            let mut ui = open(Tiles {
                way,
                snaps: true,
                ..TILES
            });
            drag_on(&mut ui, by, 4000);
            ui.advance(1000);
            assert_eq!(from_start(&mut ui, 0), PADDING - tiles * TILE, "by {by}");
        }
    }
}

#[test]
fn what_comes_at_its_end_during_a_glide_does_not_throw_it_back() {
    for way in [Way::Row, Way::Column] {
        let mut ui = open(Tiles {
            way,
            count: 20,
            ..TILES
        });
        drag_on(&mut ui, 150.0, 100);
        assert!(ui.gliding());
        let mut last = from_start(&mut ui, 0);
        for step in 0..60 {
            if step == 3 {
                ui.send(Msg::Count(40));
            }
            ui.advance(16);
            let now = from_start(&mut ui, 0);
            assert!(now <= last && now > last - 40.0, "step {step}: {last} to {now}");
            last = now;
        }
        assert!(last < -300.0, "it went on: {last}");
    }
}
