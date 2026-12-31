//! Color transitions through the harness: a node with a motion token moves to its hover color over the token's
//! duration on the application's clock, asks for frames only while it moves, and a node without one jumps.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Effects, Style};
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_theme::Color;

struct Buttons;

impl App for Buttons {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let button = |key: &str, motion: Option<&str>| {
            Element::container(key)
                .layout(zelazo_ir::LayoutStyle {
                    size: zelazo_ir::Size {
                        width: zelazo_ir::Dimension::Px(80.0),
                        height: zelazo_ir::Dimension::Px(30.0),
                    },
                    ..zelazo_ir::LayoutStyle::default()
                })
                .style(Style {
                    fill: Some("color.accent".into()),
                    effects: Effects {
                        motion: motion.map(Into::into),
                        ..Effects::default()
                    }
                    .into(),
                    ..Style::default()
                })
                .on_press(())
        };
        Element::container("root")
            .child(button("smooth", Some("motion.quick")))
            .child(button("plain", None))
    }
}

fn fill(h: &mut Harness<Buttons>, key: &str) -> Color {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { color, .. } if command.key.as_str() == key => Some(color),
            _ => None,
        })
        .expect("the button's fill")
}

#[test]
fn a_hover_color_eases_in_over_the_motion_and_then_the_window_may_sleep() {
    let mut h = Harness::new(Buttons).size(200, 40);
    let (accent, hover) = (Color::parse("#4f8cff").unwrap(), Color::parse("#6a9cff").unwrap());
    let rest = fill(&mut h, "smooth");
    assert_ne!(rest, hover);
    assert_eq!(h.next_animation_ms(), None, "nothing moves at rest");

    h.hover("smooth").unwrap();
    assert_eq!(fill(&mut h, "smooth"), rest, "it starts where it was");
    let due = h.next_animation_ms().expect("a frame is wanted while it moves");
    assert_eq!(due, h.clock().now_ms() + zelazo_scene::FRAME_MS);

    h.take_damage().unwrap();
    h.clock().advance(40);
    assert!(h.needs_frame(), "the clock passed the next frame");
    let (_, regions) = h.take_damage().unwrap();
    assert!(
        !regions.is_empty(),
        "a frame of the transition repaints the button, or a window would not show it"
    );
    let middle = fill(&mut h, "smooth");
    assert!(
        middle != rest && middle != hover,
        "{middle:?} between {rest:?} and {hover:?}"
    );
    h.clock().advance(100);
    assert_eq!(fill(&mut h, "smooth"), hover);
    assert_eq!(h.next_animation_ms(), None, "done: no more frames");
    h.take_damage().unwrap();
    assert!(!h.needs_frame(), "once a window showed the last frame");

    h.hover("plain").unwrap();
    assert_eq!(
        fill(&mut h, "plain"),
        hover,
        "without a motion token the hover color is there at once"
    );
    assert_eq!(rest, accent);
    h.assert_clean();
}

#[test]
fn reduced_motion_makes_a_motion_jump_in_every_theme_until_it_is_turned_off() {
    let mut h = Harness::new(Buttons).size(200, 40);
    h.set_reduced_motion(true);
    assert!(h.runtime().reduced_motion());
    h.hover("smooth").unwrap();
    assert_eq!(fill(&mut h, "smooth"), Color::parse("#6a9cff").unwrap(), "at once");
    assert_eq!(h.next_animation_ms(), None);
    h.set_theme(zelazo_theme::Theme::light());
    assert_eq!(
        h.runtime().theme().motion["quick"],
        zelazo_theme::Motion::None,
        "a theme set later too"
    );
    h.set_reduced_motion(false);
    assert_ne!(h.runtime().theme().motion["quick"], zelazo_theme::Motion::None);
    assert_eq!(
        h.runtime().theme().name,
        "light",
        "the theme set meanwhile, moving again"
    );
    fill(&mut h, "smooth");
    h.pointer_leave();
    fill(&mut h, "smooth");
    assert!(h.next_animation_ms().is_some(), "it eases again");
    h.assert_clean();
}

struct Panel {
    opacity: u8,
}

impl App for Panel {
    type Msg = u8;

    fn update(&mut self, opacity: u8) -> Task<u8> {
        self.opacity = opacity;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<u8> {
        Element::container("panel")
            .style(Style {
                fill: Some("#ff0000".into()),
                effects: Effects {
                    opacity: Some(self.opacity),
                    motion: Some("motion.quick".into()),
                    ..Effects::default()
                }
                .into(),
                ..Style::default()
            })
            .child(Element::text("note", "fades with its panel").style(Style {
                foreground: Some("#ffffff".into()),
                ..Style::default()
            }))
    }
}

fn alphas(h: &mut Harness<Panel>) -> (u8, u8) {
    let (list, _) = h.display_list().expect("a display list");
    let alpha = |key: &str| {
        list.commands
            .iter()
            .find_map(|command| match &command.op {
                Op::Fill { color, .. } | Op::Text { color, .. } if command.key.as_str() == key => Some(color.a),
                _ => None,
            })
            .expect("the command")
    };
    (alpha("panel"), alpha("note"))
}

#[test]
fn opacity_reaches_the_subtree_and_with_a_motion_the_whole_subtree_fades() {
    let mut h = Harness::new(Panel { opacity: 50 }).size(300, 100);
    assert_eq!(alphas(&mut h), (128, 128), "half of the fill and of the child's text");
    h.assert_clean();
    h.send(0);
    assert_eq!(alphas(&mut h), (128, 128), "a fade starts where it was");
    h.clock().advance(200);
    assert_eq!(alphas(&mut h), (0, 0));
    h.assert_clean();
    h.send(100);
    assert_eq!(alphas(&mut h), (0, 0), "starts from what was shown");
    h.clock().advance(40);
    let (panel, note) = alphas(&mut h);
    assert!(
        panel > 0 && panel < 255 && note > 0 && note < 255,
        "both on their way: {panel} {note}"
    );
    h.clock().advance(200);
    assert_eq!(alphas(&mut h), (255, 255));
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}

/// Moves its colors only while the state says so, as a list whose rows move once they were measured.
struct Late {
    moves: bool,
    fill: &'static str,
}

impl App for Late {
    type Msg = (bool, &'static str);

    fn update(&mut self, (moves, fill): Self::Msg) -> Task<Self::Msg> {
        (self.moves, self.fill) = (moves, fill);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Self::Msg> {
        Element::container("panel").style(Style {
            fill: Some(self.fill.into()),
            effects: Effects {
                motion: self.moves.then(|| "motion.quick".into()),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        })
    }
}

#[test]
fn what_was_drawn_already_does_not_appear_again_when_it_is_given_a_motion() {
    let mut h = Harness::new(Late {
        moves: false,
        fill: "#ff0000",
    })
    .size(200, 40);
    let shown = |h: &mut Harness<Late>| {
        let (list, _) = h.display_list().expect("a display list");
        list.commands.iter().find_map(|command| match command.op {
            Op::Fill { color, .. } if command.key.as_str() == "panel" => Some((color.r, color.a)),
            _ => None,
        })
    };
    assert_eq!(shown(&mut h), Some((255, 255)));
    h.send((true, "#ff0000"));
    assert_eq!(shown(&mut h), Some((255, 255)));
    assert_eq!(h.next_animation_ms(), None);
    h.send((false, "#ff0000"));
    assert_eq!(shown(&mut h), Some((255, 255)));
    h.send((true, "#000000"));
    assert_eq!(shown(&mut h), Some((255, 255)), "the new color comes from the old one");
    h.advance(1000);
    assert_eq!(shown(&mut h), Some((0, 255)));
}
