//! `Style::rotate`: a node and its subtree drawn turned about the middle of its box, and found by the pointer where
//! they are drawn.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Size, Style};
use zelazo_scene::{Op, Part};
use zelazo_test::Harness;

struct Card {
    angle: f32,
    pressed: bool,
}

impl App for Card {
    /// A new angle, or a press of the button.
    type Msg = Option<f32>;

    fn update(&mut self, msg: Option<f32>) -> Task<Option<f32>> {
        match msg {
            Some(angle) => self.angle = angle,
            None => self.pressed = !self.pressed,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Option<f32>> {
        let sized = |width: f32, height: f32| LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            ..LayoutStyle::default()
        };
        let filled = |color: &str| Style {
            fill: Some(color.into()),
            ..Style::default()
        };
        let button = Element::container("button")
            .layout(sized(50.0, 40.0))
            .style(filled(if self.pressed { "#00ff00" } else { "#0000ff" }))
            .on_press(None);
        let card = Element::container("card")
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(80.0),
                    left: Some(50.0),
                    right: None,
                    bottom: None,
                },
                ..sized(100.0, 40.0)
            })
            .style(if self.angle == 0.0 {
                filled("#ff0000")
            } else {
                filled("#ff0000").rotate(self.angle)
            })
            .child(button);
        Element::container("root").layout(sized(200.0, 200.0)).child(card)
    }
}

fn color(h: &mut Harness<Card>, x: u32, y: u32) -> [u8; 3] {
    let [r, g, b, _] = h.frame().expect("a frame").pixel(x, y).expect("a pixel");
    [r, g, b].map(|channel| {
        if channel > 200 {
            255
        } else if channel < 60 {
            0
        } else {
            128
        }
    })
}

#[test]
fn a_quarter_turn_stands_the_card_up_and_the_pointer_finds_it_there() {
    let mut h = Harness::new(Card {
        angle: 90.0,
        pressed: false,
    })
    .size(200, 200);
    assert_eq!(
        color(&mut h, 100, 60),
        [0, 0, 255],
        "the button, left in the card, is on top"
    );
    assert_eq!(color(&mut h, 100, 130), [255, 0, 0], "the rest of the card below it");
    assert_ne!(
        color(&mut h, 60, 100),
        [255, 0, 0],
        "nothing where the card's box is but it is not drawn"
    );
    let (list, _) = h.display_list().unwrap();
    let turned: Vec<_> = list
        .commands
        .iter()
        .filter(|command| command.part == Part::Turned)
        .collect();
    assert_eq!(turned.len(), 1, "the card and the button are one turned layer");
    let Op::Turned { commands, .. } = &turned[0].op else {
        panic!("a turned layer")
    };
    assert_eq!(commands.len(), 2);

    assert_eq!(
        h.click((60.0, 100.0)).unwrap(),
        None,
        "the box of the card, where it is not drawn"
    );
    assert_eq!(
        h.click((100.0, 60.0)).unwrap(),
        Some(None),
        "the button where it is drawn"
    );
    assert_eq!(
        color(&mut h, 100, 60),
        [0, 255, 0],
        "a change inside the layer draws it again"
    );
    assert_eq!(
        h.click("button").unwrap(),
        Some(None),
        "a click by key lands in the middle where it is drawn"
    );
    assert_eq!(color(&mut h, 100, 60), [0, 0, 255]);
    h.assert_clean();
}

#[test]
fn a_card_turned_part_way_is_drawn_smooth_and_turns_back_when_the_angle_goes() {
    let mut h = Harness::new(Card {
        angle: 30.0,
        pressed: false,
    })
    .size(200, 200);
    if let Some(dir) = std::env::var_os("ZELAZO_TURNED_PNG") {
        h.save_png(&std::path::Path::new(&dir).join("turned_30.png")).unwrap();
    }
    assert_eq!(color(&mut h, 100, 100), [255, 0, 0], "the middle stays where it was");
    assert_eq!(color(&mut h, 145, 115), [255, 0, 0], "the right end comes down");
    assert_ne!(color(&mut h, 145, 85), [255, 0, 0], "and leaves its corner");
    let edge = (0..200)
        .filter_map(|x| h.frame().unwrap().pixel(x, 120))
        .filter(|[r, ..]| (40..250).contains(r));
    assert!(edge.count() >= 2, "both slanted edges are smoothed");
    h.send(Some(0.0));
    assert_eq!(color(&mut h, 145, 85), [255, 0, 0], "upright again");
    let (list, _) = h.display_list().unwrap();
    assert!(list.commands.iter().all(|command| command.part != Part::Turned));
    h.assert_clean();
}

struct Tilted;

impl App for Tilted {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let picture = Element::image("photo", "missing.png").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(40.0),
                height: Dimension::Px(40.0),
            },
            ..LayoutStyle::default()
        });
        Element::container("root").child(
            Element::container("tilted")
                .style(Style::default().rotate(15.0))
                .child(Element::text("label", "Sorted \u{2191}"))
                .child(picture),
        )
    }
}

#[test]
fn what_a_turned_layer_cannot_draw_is_reported_as_elsewhere() {
    for raster in [zelazo_test::Raster::Checked, zelazo_test::Raster::OnDemand] {
        let mut h = Harness::new(Tilted).size(200, 200);
        h.set_raster(raster);
        let found = h.diagnostics().expect("diagnostics");
        assert!(
            found.has(zelazo_ir::Code::MissingGlyph),
            "{raster:?}: Noto Sans has no arrows"
        );
        assert!(
            found.has(zelazo_ir::Code::MissingAsset),
            "{raster:?}: the picture has no pixels"
        );
    }
}

struct Dial {
    angle: f32,
}

impl App for Dial {
    type Msg = f32;

    fn update(&mut self, angle: f32) -> Task<f32> {
        self.angle = angle;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .rotate(self.angle);
        style.effects.motion = Some("motion.quick".into());
        Element::container("root").child(
            Element::container("needle")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(80.0),
                        height: Dimension::Px(10.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(style),
        )
    }
}

fn shown_angle(h: &mut Harness<Dial>) -> f32 {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Turned { angle, .. } => Some(angle),
            _ => None,
        })
        .expect("the needle's layer")
}

#[test]
fn a_turned_node_with_a_motion_turns_to_its_new_angle_and_back_upright() {
    let mut h = Harness::new(Dial { angle: 0.0 }).size(200, 100);
    assert_eq!(shown_angle(&mut h), 0.0, "a layer at 0 too, so it can turn from there");
    h.send(90.0);
    assert_eq!(shown_angle(&mut h), 0.0, "it starts where it was");
    assert!(h.next_animation_ms().is_some(), "a frame is wanted while it turns");
    h.clock().advance(40);
    let between = shown_angle(&mut h);
    assert!(between > 0.0 && between < 90.0, "on its way: {between}");
    h.clock().advance(200);
    assert_eq!(shown_angle(&mut h), 90.0);
    assert_eq!(h.next_animation_ms(), None, "done");
    h.send(0.0);
    assert_eq!(shown_angle(&mut h), 90.0);
    h.clock().advance(40);
    let back = shown_angle(&mut h);
    assert!(back > 0.0 && back < 90.0, "back the other way: {back}");
    h.clock().advance(200);
    assert_eq!(shown_angle(&mut h), 0.0);
    h.assert_clean();
}

struct Lamp {
    on: bool,
    tilted: bool,
}

impl App for Lamp {
    type Msg = (bool, bool);

    fn update(&mut self, (on, tilted): (bool, bool)) -> Task<(bool, bool)> {
        (self.on, self.tilted) = (on, tilted);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<(bool, bool)> {
        let mut style = Style {
            fill: Some(if self.on { "#ffffff" } else { "#000000" }.into()),
            ..Style::default()
        };
        style.effects.motion = Some("motion.quick".into());
        let lamp = Element::container("lamp")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(40.0),
                    height: Dimension::Px(40.0),
                },
                ..LayoutStyle::default()
            })
            .style(style);
        let holder = Element::container("holder").child(lamp);
        let holder = if self.tilted {
            holder.style(Style::default().rotate(20.0))
        } else {
            holder
        };
        Element::container("root").child(holder)
    }
}

/// The lamp's fill wherever it is drawn, and how many times.
fn lamp(h: &mut Harness<Lamp>) -> (Vec<u8>, usize) {
    fn fills(commands: &[std::sync::Arc<zelazo_scene::Command>], found: &mut Vec<u8>) {
        for command in commands {
            match &command.op {
                Op::Turned { commands, .. } => fills(commands, found),
                Op::Fill { color, .. } if command.key.as_str() == "lamp" => found.push(color.r),
                _ => {}
            }
        }
    }
    let (list, _) = h.display_list().expect("a display list");
    let mut found = Vec::new();
    fills(&list.commands, &mut found);
    (found.clone(), found.len())
}

#[test]
fn colors_inside_a_turned_layer_move_over_their_motion_and_a_node_turned_leaves_no_ghost() {
    let mut h = Harness::new(Lamp {
        on: false,
        tilted: true,
    })
    .size(200, 200);
    assert_eq!(lamp(&mut h), (vec![0], 1));
    h.send((true, true));
    assert_eq!(lamp(&mut h).0, [0], "it starts from what it showed");
    h.clock().advance(40);
    let (between, _) = lamp(&mut h);
    assert!(between[0] > 0 && between[0] < 255, "on its way: {between:?}");
    h.clock().advance(200);
    assert_eq!(lamp(&mut h), (vec![255], 1));

    let mut h = Harness::new(Lamp {
        on: false,
        tilted: false,
    })
    .size(200, 200);
    assert_eq!(lamp(&mut h), (vec![0], 1));
    h.send((false, true));
    assert_eq!(lamp(&mut h), (vec![0], 1), "turned, and not also faded out upright");
    h.clock().advance(200);
    assert_eq!(lamp(&mut h), (vec![0], 1));
    h.assert_clean();
}

struct Sliding {
    x: f32,
}

impl App for Sliding {
    type Msg = f32;

    fn update(&mut self, x: f32) -> Task<f32> {
        self.x = x;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let mut style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .rotate(30.0)
        .translate(self.x, 0.0);
        style.effects.motion = Some("motion.quick".into());
        Element::container("root").child(
            Element::container("card")
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(60.0),
                        height: Dimension::Px(20.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(style),
        )
    }
}

fn layer_center(h: &mut Harness<Sliding>) -> f32 {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Turned { center: [x, _], .. } => Some(x),
            _ => None,
        })
        .expect("the card's layer")
}

#[test]
fn a_turned_node_that_moves_with_a_motion_takes_its_layer_along() {
    let mut h = Harness::new(Sliding { x: 0.0 }).size(300, 100);
    assert_eq!(layer_center(&mut h), 30.0);
    h.send(100.0);
    assert_eq!(layer_center(&mut h), 30.0, "it starts where it was");
    h.clock().advance(40);
    let between = layer_center(&mut h);
    assert!(between > 30.0 && between < 130.0, "on its way: {between}");
    h.clock().advance(200);
    assert_eq!(layer_center(&mut h), 130.0);
    h.assert_clean();
}

#[test]
fn a_turned_layer_on_a_display_with_a_scale_is_drawn_at_its_pixels() {
    let mut h = Harness::new(Card {
        angle: 30.0,
        pressed: false,
    })
    .size(300, 300)
    .scale(1.5);
    assert_eq!(
        color(&mut h, 150, 150),
        [255, 0, 0],
        "the middle of the card, at 1.5 times its place"
    );
    assert_ne!(color(&mut h, 218, 128), [255, 0, 0], "its upright corner is empty");
    assert_eq!(
        h.click((100.0, 100.0)).unwrap(),
        None,
        "the middle of the card listens for nothing"
    );
    h.assert_clean();
}
