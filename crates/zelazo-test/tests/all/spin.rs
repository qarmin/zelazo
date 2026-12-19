//! A spinning line through the harness: it turns on the application's clock, asks for a frame only at each step, and
//! the view is not built again for it. A still harness keeps it where it was drawn.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Polyline, Size, Spin, Style};
use zelazo_scene::Op;
use zelazo_test::{Channel, Harness, Tape, TapeChange, Tolerance};
use zelazo_widgets::indeterminate_bar;

struct Spinner {
    views: Arc<AtomicUsize>,
    turn_ms: u32,
}

impl App for Spinner {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        self.views.fetch_add(1, Ordering::Relaxed);
        let spin = Spin::new(self.turn_ms, 4);
        let line = Polyline::new(vec![[20.0, 4.0], [20.0, 12.0]], 2.0).spinning(spin);
        Element::container("root").child(
            Element::line("arm", line)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(40.0),
                        height: Dimension::Px(40.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(Style {
                    foreground: Some("#ffffff".into()),
                    ..Style::default()
                }),
        )
    }
}

fn arm(h: &mut Harness<Spinner>) -> Vec<[f32; 2]> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match &command.op {
            Op::Polyline { points, .. } if command.key.as_str() == "arm" => {
                Some(points.iter().map(|[x, y]| [x.round(), y.round()]).collect())
            }
            _ => None,
        })
        .expect("the arm")
}

#[test]
fn a_spinning_line_turns_a_step_at_a_time_without_building_the_view() {
    let views = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::new(Spinner {
        views: Arc::clone(&views),
        turn_ms: 1000,
    })
    .size(40, 40);
    let start = h.clock().now_ms();
    let at_rest = arm(&mut h);
    let built = views.load(Ordering::Relaxed);
    let turn_start = start - start % 1000;
    assert_eq!(
        h.next_animation_ms(),
        Some(turn_start + 250 * ((start % 1000) / 250 + 1))
    );

    h.take_damage().unwrap();
    let next = h.next_animation_ms().unwrap();
    h.clock().set(next);
    assert!(h.needs_frame(), "the next step is due");
    let (_, regions) = h.take_damage().unwrap();
    assert!(!regions.is_empty(), "the arm moved");
    let turned = arm(&mut h);
    assert_ne!(turned, at_rest);
    assert_eq!(h.next_animation_ms(), Some(next + 250));

    h.clock().set(turn_start + 1000 + 260);
    assert_eq!(
        arm(&mut h),
        vec![[36.0, 20.0], [28.0, 20.0]],
        "a quarter turn clockwise"
    );
    h.clock().set(turn_start + 2000);
    assert_eq!(arm(&mut h), vec![[20.0, 4.0], [20.0, 12.0]], "back where a turn starts");
    assert_eq!(views.load(Ordering::Relaxed), built, "no view was built for it");
    h.assert_clean();
}

#[test]
fn a_still_harness_keeps_the_line_where_it_was_drawn() {
    let views = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::new(Spinner { views, turn_ms: 1000 }).size(40, 40).still();
    let start = h.clock().now_ms();
    let turn_start = start - start % 1000;
    h.clock().set(turn_start + 1000 + 260);
    assert_eq!(
        arm(&mut h),
        vec![[20.0, 4.0], [20.0, 12.0]],
        "drawn as the view gave it"
    );
    assert_eq!(h.next_animation_ms(), None, "nothing asks for a frame");

    h.set_still(false);
    assert_eq!(
        arm(&mut h),
        vec![[36.0, 20.0], [28.0, 20.0]],
        "it turns on the clock again"
    );
    h.assert_clean();
}

fn spinner_tape(turn_ms: u32) -> Tape {
    let views = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::new(Spinner { views, turn_ms }).size(40, 40);
    let start = h.clock().now_ms();
    h.clock().set(start - start % 1000 + 1000);
    h.tape(&Tape::moments(125, 1000), |_| Ok(())).expect("a tape")
}

#[test]
fn a_tape_holds_the_turn_of_a_spinner_and_its_comparison_names_another_speed() {
    let tape = spinner_tape(1000);
    let arm = tape.tracks.iter().find(|track| track.path.ends_with("arm")).unwrap();
    let turns: Vec<Option<f32>> = arm.looks.iter().map(|look| look.and_then(|look| look.turn)).collect();
    let quarter = [0.0, 0.0, 90.0, 90.0, 180.0, 180.0, 270.0, 270.0, 0.0].map(Some);
    assert_eq!(turns, quarter, "a step every 250 ms");
    assert!(tape.compare(&spinner_tape(1000), Tolerance::default()).is_empty());
    let faster = spinner_tape(500);
    assert_eq!(
        tape.compare(&faster, Tolerance::default()).lines(),
        ["image (arm) moves 125-1000 ms instead of 250-1000 ms"]
    );
    let loose = Tolerance {
        ms: 200,
        ..Tolerance::default()
    };
    let faster = tape.compare(&faster, loose);
    let turn = faster.changes.iter().find_map(|change| match change {
        TapeChange::Curve {
            channel: Channel::Turn,
            at_ms,
            before,
            after,
            ..
        } => Some((*at_ms, before.as_str(), after.as_str())),
        _ => None,
    });
    assert_eq!(turn, Some((500, "180 deg", "0 deg")), "half a turn apart: {faster}");
}

struct Clock;

impl App for Clock {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        Element::text("state", if cx.still() { "still" } else { "moving" })
    }
}

#[test]
fn a_view_reads_whether_the_screen_is_still_and_is_built_again_when_that_changes() {
    let mut h = Harness::new(Clock).size(80, 20);
    assert_eq!(
        h.text("state").as_deref(),
        Some("moving"),
        "a test sees what moves by itself"
    );
    h.set_still(true);
    assert_eq!(h.text("state").as_deref(), Some("still"));
    assert!(h.runtime().is_still());
    h.assert_clean();
}

struct Scanning;

impl App for Scanning {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("root").child(indeterminate_bar("scan", "Scanning").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(100.0),
                height: Dimension::Px(8.0),
            },
            ..LayoutStyle::default()
        }))
    }
}

fn segment_span(h: &mut Harness<Scanning>) -> (f32, f32) {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match &command.op {
            Op::Polyline { .. } if command.key.as_str() == "scan-segment" => {
                let rect = command.op.rect();
                Some((rect.x, rect.x + rect.width))
            }
            _ => None,
        })
        .expect("the segment")
}

#[test]
fn an_indeterminate_bar_slides_its_segment_through_the_bar_on_the_clock() {
    let mut h = Harness::new(Scanning).size(100, 8);
    let start = h.clock().now_ms();
    let pass_start = start - start % 1400;
    h.clock().set(pass_start + 1400);
    let (_, right) = segment_span(&mut h);
    assert!(right <= 0.5, "the pass starts outside the left edge: {right}");
    h.clock().set(pass_start + 2100 + 20);
    let (left, right) = segment_span(&mut h);
    assert!(
        left > 0.0 && right < 100.0,
        "halfway it is inside the bar: {left}..{right}"
    );
    h.clock().set(pass_start + 2800 - 20);
    let (left, _) = segment_span(&mut h);
    assert!(left > 90.0, "the pass ends at the right edge: {left}");
    h.assert_clean();
}
