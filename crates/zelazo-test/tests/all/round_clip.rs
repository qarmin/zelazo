//! A clipping node with round corners (a menu, a dialog) cuts what lies inside it along those corners.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Overflow, Position, Size, Style};
use zelazo_scene::{MemoryAssets, Rgba8Image};
use zelazo_test::Harness;
use zelazo_widgets::virtual_list;

struct Menu {
    clips: bool,
}

impl App for Menu {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let overflow = if self.clips { Overflow::Clip } else { Overflow::Visible };
        let row = Element::container("row")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("#ff0000".into()),
                ..Style::default()
            });
        Element::container("root").child(
            Element::container("menu")
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: zelazo_ir::Edges {
                        top: Some(20.0),
                        left: Some(20.0),
                        right: None,
                        bottom: None,
                    },
                    size: Size {
                        width: Dimension::Px(100.0),
                        height: Dimension::Px(60.0),
                    },
                    overflow_x: overflow,
                    overflow_y: overflow,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    radius: Some("radius.lg".into()),
                    ..Style::default()
                })
                .child(row),
        )
    }
}

fn red(pixel: Option<[u8; 4]>) -> bool {
    pixel.is_some_and(|[r, g, b, _]| r > 200 && g < 60 && b < 60)
}

#[test]
fn what_lies_in_a_round_clipping_box_is_cut_along_its_corners() {
    let mut h = Harness::new(Menu { clips: true }).size(200, 120);
    let frame = h.frame().unwrap();
    assert!(!red(frame.pixel(20, 20)), "the corner is cut off");
    assert!(!red(frame.pixel(21, 21)));
    assert!(red(frame.pixel(30, 21)), "the top edge past the corner is not");
    assert!(red(frame.pixel(70, 35)), "nor the middle");
    assert!(red(frame.pixel(20, 45)), "nor a row below the corner's reach");
    h.assert_clean();

    let mut h = Harness::new(Menu { clips: false }).size(200, 120);
    let frame = h.frame().unwrap();
    assert!(red(frame.pixel(20, 20)), "a box that does not clip cuts nothing");
}

/// A list with round corners whose rows are pictures in round tiles.
struct Wall;

const TILE: f32 = 40.0;

impl App for Wall {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let tile = |row: usize| {
            let style = Style {
                radius: Some("radius.lg".into()),
                ..Style::default()
            };
            let clip = LayoutStyle {
                size: Size {
                    width: Dimension::Px(TILE),
                    height: Dimension::Px(TILE),
                },
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            };
            let picture = Element::image(
                format!("photo-{row}"),
                if row.is_multiple_of(2) { "red" } else { "blue" },
            );
            let picture = picture.width(TILE).height(TILE);
            Element::container(format!("tile-{row}"))
                .layout(clip)
                .style(style)
                .child(picture)
        };
        virtual_list(cx, "wall", "Wall", 100, TILE).height(150.0).build(tile)
    }
}

#[test]
fn a_picture_in_a_round_tile_of_a_list_is_drawn_once_wherever_the_list_is_scrolled() {
    let one_color = |pixel: [u8; 4]| Rgba8Image {
        width: 2,
        height: 2,
        data: pixel.repeat(4),
    };
    let assets = MemoryAssets::default()
        .with("red", one_color([255, 0, 0, 255]))
        .with("blue", one_color([0, 0, 255, 255]));
    let mut h = Harness::new(Wall).size(120, 200).assets(assets);
    for by in [0.0, 13.0, 27.0, 111.0, 1000.0, -500.0] {
        h.scroll("wall", 0.0, by).unwrap();
        let tree = h.tree().unwrap();
        let list = h.rect("wall").unwrap();
        let tiles: Vec<_> = (tree.nodes.iter())
            .filter_map(|node| {
                Some((
                    node.key.as_str().strip_prefix("tile-")?.parse::<usize>().ok()?,
                    node.rect,
                ))
            })
            .collect();
        let frame = h.frame().unwrap();
        let x = (list.x + 1.0 + TILE / 2.0) as u32;
        for y in 0..200 {
            let at = y as f32 + 0.5;
            let inside = at > list.y + 2.0 && at < list.bottom() - 2.0;
            let tile = tiles.iter().find(|(_, rect)| at > rect.y && at < rect.bottom());
            let wanted = tile.filter(|_| inside).map(|(row, _)| row % 2 == 0);
            let [red, _, blue, _] = frame.pixel(x, y).unwrap();
            let drawn = (red > 200 || blue > 200).then_some(red > 200);
            if inside || at < list.y || at > list.bottom() {
                assert_eq!(drawn, wanted, "row of pixels {y} after a scroll by {by}");
            }
        }
    }
    h.assert_clean();
}
