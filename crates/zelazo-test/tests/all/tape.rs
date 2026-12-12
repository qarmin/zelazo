//! Animation tapes: a card that slides and changes color when pressed, taped twice with something changed between
//! the runs (the motion's curve or length, the end color, no motion at all), and each change named by the comparison.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style};
use zelazo_test::{Channel, Harness, StoredTape, StoredTapeError, StoredTapeMode, Tape, TapeChange, Tolerance};
use zelazo_theme::{Curve, Motion, Theme};

struct Slide {
    moved: bool,
    motion: bool,
    end: &'static str,
}

impl App for Slide {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.moved = !self.moved;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let mut style = Style {
            fill: Some(if self.moved { self.end } else { "#202020" }.into()),
            ..Style::default()
        }
        .translate(if self.moved { 100.0 } else { 0.0 }, 0.0);
        if self.motion {
            style.effects.motion = Some("motion.quick".into());
        }
        let card = Element::container("card")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(40.0),
                },
                ..LayoutStyle::default()
            })
            .style(style)
            .on_press(());
        Element::container("root").child(card)
    }
}

fn tape_of(motion: Motion, end: &'static str) -> Tape {
    let mut theme = Theme::dark();
    theme.motion.insert("quick".to_owned(), motion);
    let mut h = Harness::new(Slide {
        moved: false,
        motion: true,
        end,
    })
    .theme(theme)
    .size(300, 60);
    h.tape(&Tape::moments(16, 400), |h| h.click("card")).expect("a tape")
}

fn ease(duration_ms: u32, curve: Curve) -> Motion {
    Motion::Ease { duration_ms, curve }
}

#[test]
fn a_tape_holds_only_what_moves_and_where_it_settles() {
    let tape = tape_of(ease(120, Curve::Linear), "#4f8cff");
    assert_eq!(tape.tracks.len(), 1, "the root does not move: {tape:#?}");
    let card = &tape.tracks[0];
    assert_eq!(card.path, "root/card");
    assert_eq!(card.rest.and_then(|look| look.drawn), Some([0.0, 0.0, 80.0, 40.0]));
    let end = card.looks.last().copied().flatten().unwrap();
    assert_eq!(end.drawn, Some([100.0, 0.0, 80.0, 40.0]));
    assert_eq!(end.fill.map(|color| color.to_string()), Some("#4f8cff".to_owned()));
    let half = card.looks[4].unwrap().drawn.unwrap()[0];
    assert!(40.0 < half && half < 70.0, "64 ms into 120 linear ms: {half}");
    assert_eq!(tape.settled_ms(), Some(128), "the first moment after 120 ms");
    assert!(!tape.animating.last().unwrap());
    let json = serde_json::to_string(&tape).unwrap();
    assert_eq!(serde_json::from_str::<Tape>(&json).unwrap(), tape, "{json}");
}

#[test]
fn the_same_animation_twice_has_no_differences() {
    let a = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    let b = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    assert!(a.compare(&b, Tolerance::default()).is_empty());
}

#[test]
fn another_curve_over_the_same_time_is_a_curve_change_at_the_moment_it_strays_most() {
    let a = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    let b = tape_of(ease(120, Curve::Linear), "#4f8cff");
    let diff = a.compare(&b, Tolerance::default());
    assert!(
        diff.changes
            .iter()
            .all(|change| matches!(change, TapeChange::Curve { .. })),
        "{diff}"
    );
    let channels: Vec<Channel> = diff
        .changes
        .iter()
        .filter_map(|change| match change {
            TapeChange::Curve { channel, .. } => Some(*channel),
            _ => None,
        })
        .collect();
    assert_eq!(channels, [Channel::X, Channel::Fill], "{diff}");
    assert_eq!(
        diff.lines(),
        [
            "group (card) x at 48 ms is 40 px instead of 78.4 px",
            "group (card) fill at 48 ms is #334b79 instead of #4575cf",
        ]
    );
}

#[test]
fn a_longer_motion_is_timing_and_settling() {
    let a = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    let b = tape_of(ease(250, Curve::EaseOut), "#4f8cff");
    assert_eq!(
        a.compare(&b, Tolerance::default()).lines(),
        [
            "the screen settles at 256 ms instead of 128 ms",
            "group (card) moves 16-256 ms instead of 16-128 ms",
        ]
    );
    let loose = Tolerance {
        ms: 200,
        ..Tolerance::default()
    };
    assert!(
        a.compare(&b, loose)
            .changes
            .iter()
            .all(|change| matches!(change, TapeChange::Curve { .. }))
    );
}

#[test]
fn another_end_color_is_said_once_as_the_end_and_a_jump_as_a_motion_in_one_step() {
    let a = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    let b = tape_of(ease(120, Curve::EaseOut), "#ff8c4f");
    assert_eq!(
        a.compare(&b, Tolerance::default()).lines(),
        ["group (card) ends with fill #ff8c4f instead of #4f8cff"]
    );
    let jump = tape_of(Motion::None, "#4f8cff");
    assert_eq!(
        a.compare(&jump, Tolerance::default()).lines(),
        [
            "the screen settles at 0 ms instead of 128 ms",
            "group (card) moves at 0 ms in one step instead of 16-128 ms",
        ]
    );
}

#[test]
fn a_stored_tape_is_written_once_then_holds_the_animation_like_a_golden_screenshot() {
    let dir = std::env::temp_dir().join(format!("zelazo-stored-tape-{}", std::process::id()));
    let path = dir.join("card.tape.json");
    let tape = tape_of(ease(120, Curve::EaseOut), "#4f8cff");
    let tolerance = Tolerance::default();
    assert!(matches!(
        tape.check_stored_as(&path, tolerance, StoredTapeMode::Compare),
        Err(StoredTapeError::Missing { .. })
    ));
    assert_eq!(
        tape.check_stored_as(&path, tolerance, StoredTapeMode::Write).unwrap(),
        StoredTape::Written
    );
    assert_eq!(
        tape.check_stored_as(&path, tolerance, StoredTapeMode::Compare).unwrap(),
        StoredTape::Matches
    );
    let longer = tape_of(ease(250, Curve::EaseOut), "#4f8cff");
    let error = longer
        .check_stored_as(&path, tolerance, StoredTapeMode::Compare)
        .unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("- the screen settles at 256 ms instead of 128 ms\n- group (card) moves 16-256 ms"),
        "{message}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
