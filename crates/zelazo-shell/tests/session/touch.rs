//! Fingers on a touch screen: presses, scrolling and glides.

use zelazo_ir::NodeKey;
use zelazo_shell::{Finger, Session};

use crate::app::{Page, center, damaged, session};

#[test]
fn a_finger_presses_like_the_main_button_and_leaves_nothing_hovered() {
    let mut session = session();
    let (x, y) = center(&mut session, "count");
    session.touch(7, Finger::Down, (x, y), 100);
    assert_eq!(
        session.harness().runtime().ui().pressed.as_ref().map(NodeKey::as_str),
        Some("count")
    );
    // A second finger is not the pointer: it neither moves it nor lets go of the press.
    session.touch(8, Finger::Down, (300.0, 290.0), 110);
    session.touch(8, Finger::Up, (300.0, 290.0), 120);
    assert_eq!(session.harness().app().count, 0);
    session.touch(7, Finger::Moved, (x + 2.0, y + 1.0), 130);
    session.touch(7, Finger::Up, (x + 2.0, y + 1.0), 140);
    assert_eq!(
        session.harness().app().count,
        1,
        "down and up on one control is a press of it"
    );
    let ui = session.harness().runtime().ui();
    assert_eq!(
        (ui.hover.as_ref(), ui.pressed.as_ref()),
        (None, None),
        "no pointer rests on a touch screen"
    );

    session.touch(9, Finger::Down, (x, y), 1000);
    session.touch(9, Finger::Cancelled, (x, y), 1010);
    assert_eq!(
        session.harness().app().count,
        1,
        "a touch the system took away presses nothing"
    );
    assert_eq!(session.harness().runtime().ui().pressed, None);
    session.touch(9, Finger::Up, (x, y), 1020);
    session.touch(10, Finger::Down, (x, y), 2000);
    session.touch(10, Finger::Up, (x, y), 2010);
    assert_eq!(session.harness().app().count, 2, "the next finger is the pointer again");
}

#[test]
fn a_finger_that_moves_scrolls_the_list_under_it_and_a_mouse_drag_does_not() {
    let mut session = session();
    let (x, y) = center(&mut session, "list");
    let offset = |session: &mut Session<Page>| {
        session
            .harness_mut()
            .runtime()
            .ui()
            .scroll
            .iter()
            .find(|(key, _)| key.as_str() == "list")
            .map_or(0.0, |(_, offset)| offset.y)
    };
    session.pointer_moved(x, y);
    session.button(true, 100);
    session.pointer_moved(x, y - 30.0);
    session.button(false, 200);
    assert_eq!(offset(&mut session), 0.0, "a mouse drag is not a pan");

    session.touch(1, Finger::Down, (x, y), 1000);
    session.touch(1, Finger::Moved, (x, y - 12.0), 1010);
    session.touch(1, Finger::Moved, (x, y - 30.0), 1020);
    session.touch(1, Finger::Up, (x, y - 30.0), 1030);
    assert_eq!(offset(&mut session), 30.0, "the content went up with the finger");
    assert!(!session.harness().drag_scrolls_now(), "the mouse is a mouse again");
    assert_ne!(damaged(&mut session), Some(0));
}

#[test]
fn a_finger_lifted_at_speed_glides_on_and_the_window_wakes_only_until_it_stops() {
    let mut session = session();
    let (x, y) = center(&mut session, "list");
    let offset = |session: &Session<Page>| {
        session
            .harness()
            .runtime()
            .ui()
            .scroll
            .iter()
            .find(|(key, _)| key.as_str() == "list")
            .map_or(0.0, |(_, offset)| offset.y)
    };
    damaged(&mut session);
    for (step, at) in [1000, 1016, 1032].into_iter().enumerate() {
        session.set_time(at);
        let finger = if step == 0 { Finger::Down } else { Finger::Moved };
        session.touch(1, finger, (x, y - 15.0 * step as f32), at);
    }
    session.touch(1, Finger::Up, (x, y - 30.0), 1032);
    assert_eq!(offset(&session), 30.0);
    let wake = session.next_timer_ms().expect("a glide wakes the window");
    assert!(wake <= 1048, "{wake}");
    let mut last = offset(&session);
    while let Some(now) = session.next_timer_ms() {
        session.set_time(now);
        assert!(session.needs_frame());
        damaged(&mut session);
        assert!(offset(&session) >= last);
        last = offset(&session);
        assert!(now < 3000, "the glide stops");
    }
    assert!(last > 30.0, "it went on after the finger: {last}");
    assert!(!session.needs_frame(), "at rest nothing is drawn");
}

#[test]
fn a_touch_the_system_takes_away_in_the_middle_of_a_pan_leaves_the_list_where_it_was() {
    let mut session = session();
    let (x, y) = center(&mut session, "list");
    for (step, at) in [1000, 1016, 1032].into_iter().enumerate() {
        session.set_time(at);
        let finger = if step == 0 { Finger::Down } else { Finger::Moved };
        session.touch(1, finger, (x, y - 10.0 * step as f32), at);
    }
    session.touch(1, Finger::Cancelled, (x, y - 20.0), 1040);
    damaged(&mut session);
    let offset = session
        .harness()
        .runtime()
        .ui()
        .scroll
        .iter()
        .find(|(key, _)| key.as_str() == "list")
        .map_or(0.0, |(_, offset)| offset.y);
    assert_eq!(offset, 20.0, "no further than the finger took it");
    assert_eq!(session.next_timer_ms(), None, "and no glide");
}

#[test]
fn a_finger_on_a_scrolling_list_lights_nothing_up_before_it_is_known_to_be_a_tap() {
    let mut session = session();
    let (x, y) = center(&mut session, "list");
    session.touch(1, Finger::Down, (x, y), 1000);
    session.touch(1, Finger::Moved, (x, y - 3.0), 1010);
    let ui = session.harness().runtime().ui();
    assert_eq!((ui.hover.as_ref(), ui.pressed.as_ref()), (None, None));
    session.touch(1, Finger::Moved, (x, y - 40.0), 1020);
    session.touch(1, Finger::Up, (x, y - 40.0), 1030);
    let ui = session.harness().runtime().ui();
    assert_eq!((ui.hover.as_ref(), ui.pressed.as_ref()), (None, None));
}

#[test]
fn a_row_that_listens_for_the_press_hears_it_only_when_the_finger_lifts_as_a_tap() {
    let mut session = session();
    let (x, y) = center(&mut session, "row0");
    session.touch(1, Finger::Down, (x, y), 1000);
    assert_eq!(
        session.harness().app().picked,
        None,
        "a finger that may pan has chosen nothing yet"
    );
    session.touch(1, Finger::Moved, (x, y - 30.0), 1010);
    session.touch(1, Finger::Up, (x, y - 30.0), 1020);
    assert_eq!(session.harness().app().picked, None, "a pan chooses nothing");

    let mut session = crate::app::session();
    let (x, y) = center(&mut session, "row1");
    session.touch(2, Finger::Down, (x, y), 2000);
    session.touch(2, Finger::Up, (x, y), 2050);
    assert_eq!(session.harness().app().picked, Some(1), "a tap chooses on its release");
}

fn tap(session: &mut Session<Page>, id: u64, at: (f32, f32), at_ms: u64) {
    session.touch(id, Finger::Down, at, at_ms);
    session.touch(id, Finger::Up, at, at_ms + 40);
}

#[test]
fn two_quick_taps_are_a_double_click_although_a_finger_never_lands_on_one_spot() {
    let mut session = session();
    let (x, y) = center(&mut session, "count");
    tap(&mut session, 1, (x, y), 100);
    tap(&mut session, 2, (x + 14.0, y - 6.0), 300);
    let app = session.harness().app();
    assert_eq!((app.count, app.opened), (1, 1));

    session.pointer_moved(x, y);
    session.button(true, 2000);
    session.button(false, 2040);
    session.pointer_moved(x + 14.0, y - 6.0);
    session.button(true, 2200);
    session.button(false, 2240);
    let app = session.harness().app();
    assert_eq!((app.count, app.opened), (3, 1), "a mouse stays where it is");
}

#[test]
fn a_tap_after_a_swipe_from_the_same_spot_is_a_first_click() {
    let mut session = session();
    let (x, y) = center(&mut session, "count");
    session.touch(1, Finger::Down, (x, y), 100);
    session.touch(1, Finger::Moved, (x, y + 60.0), 140);
    session.touch(1, Finger::Up, (x, y + 60.0), 160);
    tap(&mut session, 2, (x, y), 300);
    let app = session.harness().app();
    assert_eq!((app.count, app.opened), (1, 0));
}
