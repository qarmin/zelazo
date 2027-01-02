//! The window's input logic without a window: a `Session` is driven the way winit drives it.

mod app;
mod away;
mod crossing;
mod cursor;
mod faults;
mod hints;
mod middle_scroll;
mod moves;
mod pick;
mod pinch;
mod rows;
mod spring;
mod touch;
mod touchpad;
mod windows;

use app::{center, click, damaged, session};
use zelazo_app::{Key, Modifiers};
use zelazo_shell::{BLINK_MS, Cursor};

#[test]
fn the_first_paint_is_the_whole_window_and_an_idle_one_changes_nothing() {
    let mut session = session();
    assert!(session.needs_frame());
    assert_eq!(damaged(&mut session), None);
    assert!(!session.needs_frame());
    assert_eq!(damaged(&mut session), Some(0));
}

#[test]
fn moving_inside_one_control_asks_for_no_frame_and_entering_it_repaints_only_it() {
    let mut session = session();
    session.paint().unwrap();
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y);
    assert!(session.needs_frame());
    let pixels = damaged(&mut session).unwrap();
    assert!(pixels > 0 && pixels < 320 * 300 / 5, "{pixels} pixels for a hover");
    for step in 1..5 {
        session.pointer_moved(x + step as f32, y);
        assert!(!session.needs_frame(), "still the same button");
    }
    session.pointer_left();
    assert!(session.needs_frame());
    assert!(damaged(&mut session).unwrap() > 0);
}

#[test]
fn clicks_reach_the_application_and_two_quick_ones_are_a_double_click() {
    let mut session = session();
    click(&mut session, "count", 1000);
    assert_eq!((session.harness().app().count, session.harness().app().opened), (1, 0));
    click(&mut session, "count", 1100);
    assert_eq!((session.harness().app().count, session.harness().app().opened), (1, 1));
    click(&mut session, "count", 5000);
    assert_eq!((session.harness().app().count, session.harness().app().opened), (2, 1));
}

#[test]
fn a_press_released_elsewhere_and_a_press_on_a_disabled_control_do_nothing() {
    let mut session = session();
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y);
    session.button(true, 0);
    let (x, y) = center(&mut session, "slow");
    session.pointer_moved(x, y);
    session.button(false, 50);
    click(&mut session, "locked", 2000);
    let app = session.harness().app();
    assert_eq!((app.count, app.done), (0, None));
    session.paint().unwrap();
    session.harness_mut().assert_clean();
}

#[test]
fn keys_go_to_the_focused_field_with_the_held_modifiers() {
    let mut session = session();
    click(&mut session, "name", 0);
    for key in [Key::Char('a'), Key::Char('b'), Key::Space, Key::Char('c')] {
        session.key(key);
    }
    assert_eq!(session.harness().app().name, "ab c");
    session.set_modifiers(Modifiers::CTRL);
    session.key(Key::Char('a'));
    session.key(Key::Char('c'));
    session.set_modifiers(Modifiers::NONE);
    assert_eq!(session.harness_mut().clipboard().as_deref(), Some("ab c"));
    session.key(Key::Backspace);
    assert_eq!(session.harness().app().name, "");
}

#[test]
fn the_wheel_scrolls_what_is_under_the_pointer() {
    let mut session = session();
    session.wheel(0.0, 40.0);
    let (x, y) = center(&mut session, "list");
    session.pointer_moved(x, y);
    session.wheel(0.0, 15.0);
    session.wheel(0.0, 25.0);
    assert!(session.needs_frame(), "a turned wheel waits for the next frame");
    let offset = session
        .harness_mut()
        .runtime()
        .ui()
        .scroll
        .iter()
        .find(|(key, _)| key.as_str() == "list")
        .map(|(_, offset)| offset.y);
    assert_eq!(offset, Some(40.0));
    assert_ne!(damaged(&mut session), Some(0));
}

#[test]
fn wheel_turns_sent_over_the_control_socket_wait_for_the_frame() {
    let mut session = session();
    let (x, y) = center(&mut session, "list");
    for _ in 0..3 {
        let request = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"window","params":{{"wheel":{{"x":{x},"y":{y},"dx":0,"dy":10}}}}}}"#
        );
        session.request(&request);
    }
    let applied = session
        .harness()
        .runtime()
        .ui()
        .scroll
        .keys()
        .any(|key| key.as_str() == "list");
    assert!(!applied, "the turns are summed, not applied one by one");
    assert!(session.needs_frame());
    let offset = session
        .harness_mut()
        .runtime()
        .ui()
        .scroll
        .iter()
        .find(|(key, _)| key.as_str() == "list")
        .map(|(_, offset)| offset.y);
    assert_eq!(offset, Some(30.0));
}

#[test]
fn a_task_started_by_a_click_is_delivered() {
    let mut session = session();
    click(&mut session, "slow", 0);
    session.deliver_tasks();
    assert_eq!(session.harness().app().done, Some(7));
}

#[test]
fn a_resize_paints_the_whole_window_at_the_new_size() {
    let mut session = session();
    session.paint().unwrap();
    session.resized(400, 200);
    let paint = session.paint().unwrap();
    assert_eq!((paint.size, paint.damage.is_none()), ((400, 200), true));
}

#[test]
fn the_control_protocol_drives_the_same_application_and_reports_the_window() {
    let mut session = session();
    session.paint().unwrap();
    let answer = session
        .request(r#"{"jsonrpc":"2.0","id":1,"method":"input","params":{"action":"click","target":{"key":"count"}}}"#)
        .unwrap();
    assert!(answer.contains("Count"), "{answer}");
    assert_eq!(session.harness().app().count, 1);
    assert!(session.needs_frame(), "the window must show what the controller did");
    assert!(damaged(&mut session).is_some_and(|pixels| pixels > 0));
    session.request(r#"{"jsonrpc":"2.0","id":2,"method":"tree"}"#).unwrap();
    assert_eq!(damaged(&mut session), Some(0), "looking at the tree changes no pixel");

    let answer = session.request(r#"{"jsonrpc":"2.0","id":3,"method":"hello"}"#).unwrap();
    let value: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert!(
        value["result"]["methods"]
            .as_array()
            .is_some_and(|methods| methods.contains(&"window".into())),
        "a window lists the method only it answers: {answer}"
    );

    session.counters.presented_frames = 3;
    session.counters.lost_frames = 2;
    let answer = session
        .request(r#"{"jsonrpc":"2.0","id":7,"method":"window"}"#)
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(value["id"], 7);
    assert_eq!(value["result"]["presented_frames"], 3);
    assert_eq!(value["result"]["lost_frames"], 2);
    assert_eq!(
        (&value["result"]["width"], &value["result"]["height"]),
        (&320.into(), &300.into())
    );
    assert_eq!(
        session.request(r#"{"jsonrpc":"2.0","method":"window"}"#),
        None,
        "a notification"
    );
    assert!(value["result"].get("frames").is_none(), "only when asked");
    let answer = session
        .request(r#"{"jsonrpc":"2.0","id":9,"method":"window","params":{"frames":true}}"#)
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&answer).unwrap();
    let pacing: zelazo_shell::FramePacing = serde_json::from_value(value["result"]["frames"].clone()).unwrap();
    assert_eq!(pacing.frames, 0, "a session without a window presents nothing itself");

    let answer = session.request(r#"{"jsonrpc":"2.0","id":8,"method":"stats"}"#).unwrap();
    let value: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(value["result"]["window"]["presented_frames"], 3, "{answer}");
    let stats: zelazo_test::FrameStats = serde_json::from_value(value["result"].clone()).unwrap();
    assert_eq!(stats.window.map(|w| w.caret_blink), Some(true));
}

#[test]
fn a_headless_harness_reports_no_window_in_its_stats() {
    let mut session = session();
    assert!(session.harness_mut().stats().unwrap().window.is_none());
    session.request(r#"{"jsonrpc":"2.0","id":1,"method":"tree"}"#).unwrap();
    assert!(
        session.harness_mut().stats().unwrap().window.is_some(),
        "a session is a window"
    );
}

#[test]
fn the_debug_overlay_outlines_what_was_repainted_and_reports_the_last_frame() {
    let mut session = session();
    assert!(session.paint().unwrap().overlay.is_none(), "off unless asked for");
    let answer = session
        .request(r#"{"jsonrpc":"2.0","id":1,"method":"window","params":{"debug_overlay":true}}"#)
        .unwrap();
    assert!(answer.contains(r#""debug_overlay":true"#), "{answer}");
    assert!(!session.set_debug_overlay(true), "already on");
    assert!(!session.clock_frozen());
    let frozen = session
        .request(r#"{"jsonrpc":"2.0","id":2,"method":"window","params":{"clock_frozen":true}}"#)
        .unwrap();
    assert!(
        frozen.contains(r#""clock_frozen":true"#) && session.clock_frozen(),
        "{frozen}"
    );
    // What `WindowOptions::frozen_clock` and `ZELAZO_CLOCK=frozen` set before the first frame.
    session.set_clock_frozen(false);
    let running = session
        .request(r#"{"jsonrpc":"2.0","id":3,"method":"window"}"#)
        .unwrap();
    assert!(running.contains(r#""clock_frozen":false"#), "{running}");
    assert!(running.contains(r#""still":false"#), "{running}");
    let still = session
        .request(r#"{"jsonrpc":"2.0","id":4,"method":"window","params":{"still":true}}"#)
        .unwrap();
    assert!(
        still.contains(r#""still":true"#) && session.harness().runtime().is_still(),
        "{still}"
    );

    session.counters.renderer = zelazo_test::RenderPath::Gpu;
    session.counters.last_paint_us = 1250;
    session.counters.stages.layout_us = 500;
    session.counters.draw_calls = 2;
    (session.counters.last_gpu_us, session.counters.slowest_gpu_us) = (Some(800), Some(1200));
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y);
    let button = session.harness_mut().rect("count").unwrap();
    let scene = session.scene().unwrap();
    let overlay = scene.overlay.expect("the overlay");
    let outlines: Vec<_> = overlay
        .commands
        .iter()
        .filter(|command| command.key.as_str().starts_with("overlay.damage."))
        .map(|command| command.op.rect())
        .collect();
    assert!(!outlines.is_empty());
    assert!(
        outlines
            .iter()
            .all(|r| r.x >= button.x - 4.0 && r.right() <= button.right() + 4.0),
        "only the hovered button: {outlines:?}"
    );
    let text: Vec<_> = overlay
        .commands
        .iter()
        .filter_map(|command| match &command.op {
            zelazo_scene::Op::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(text[0].contains("paint 1.25 ms"), "{text:?}");
    assert!(
        text[1].ends_with(&format!("changed: {} regions", outlines.len())),
        "{text:?}"
    );
    assert!(text.iter().any(|line| line.contains("calls 2")), "{text:?}");
    assert!(text.contains(&"gpu 0.80 ms  slowest gpu 1.20 ms"), "{text:?}");
    assert!(text[2].contains("layout 0.50 ms  scene 0.00 ms"), "{text:?}");
    // A hover builds no view: no node changed and every command but the hovered button's is the last frame's.
    let made = text
        .iter()
        .find(|line| line.starts_with("nodes "))
        .copied()
        .unwrap_or_default();
    assert!(made.contains("  changed 0  placed "), "{text:?}");
    assert!(!made.ends_with("kept 0"), "{text:?}");
    let panel = overlay
        .commands
        .iter()
        .find(|command| command.key.as_str() == "overlay.panel")
        .map(|command| command.op.rect())
        .unwrap();
    assert!(
        panel.right() <= 320.0 - 8.0 + 0.01 && panel.x >= 8.0,
        "inside the window: {panel:?}"
    );

    session.resized(400, 200);
    let whole = session.scene().unwrap().overlay.unwrap();
    assert_eq!(
        whole.commands[0].op.rect(),
        zelazo_layout::Rect::new(0.0, 0.0, 400.0, 200.0)
    );
    let idle = session.scene().unwrap();
    assert_eq!(idle.damage, Some(Vec::new()));
    let idle = idle.overlay.unwrap();
    assert_eq!(
        idle.commands[0].key.as_str(),
        "overlay.panel",
        "nothing repainted, nothing outlined"
    );

    let reference = session.harness_mut().frame().unwrap().clone();
    assert!(session.set_debug_overlay(false));
    assert_eq!(
        session.harness_mut().frame().unwrap(),
        &reference,
        "the overlay never reaches the reference frame"
    );
    assert!(session.scene().unwrap().overlay.is_none());
}

#[test]
fn the_caret_blinks_only_in_a_focused_field_of_a_focused_window_and_typing_shows_it() {
    let mut session = session();
    session.set_time(1000);
    session.paint().unwrap();
    assert_eq!(session.blink(), None, "no caret on screen");
    click(&mut session, "name", 1000);
    session.paint().unwrap();
    assert_eq!(session.blink(), None, "the window does not have the keyboard");

    session.set_window_focused(true);
    assert_eq!(session.blink(), Some(1000 + BLINK_MS));
    let lit = session.paint().unwrap().rgba.to_vec();
    session.set_time(1000 + BLINK_MS - 1);
    session.blink();
    assert!(!session.needs_frame(), "not yet");

    session.set_time(1000 + BLINK_MS);
    assert_eq!(session.blink(), Some(1000 + 2 * BLINK_MS));
    assert!(session.needs_frame());
    let off = damaged(&mut session).expect("regions, not the whole window");
    assert!(off > 0 && off < 400, "only the caret is repainted: {off} pixels");
    assert_ne!(session.paint().unwrap().rgba, lit.as_slice());
    assert!(session.harness().has_caret(), "hidden, not gone");

    session.key(Key::Char('a'));
    session.set_time(1000 + BLINK_MS + 10);
    assert_eq!(
        session.blink(),
        Some(1000 + 2 * BLINK_MS),
        "typing lit it and started the period again"
    );
    let typed = session.paint().unwrap().rgba.to_vec();
    session.set_time(1000 + 2 * BLINK_MS);
    session.blink();
    session.set_time(1000 + 3 * BLINK_MS);
    session.blink();
    assert_eq!(session.paint().unwrap().rgba, typed.as_slice(), "off and on again");

    session.set_time(1000 + 4 * BLINK_MS);
    session.blink();
    assert_ne!(session.paint().unwrap().rgba, typed.as_slice(), "off");
    session.set_window_focused(false);
    assert_eq!(session.blink(), None);
    assert_eq!(
        session.paint().unwrap().rgba,
        typed.as_slice(),
        "a window without the keyboard keeps it lit"
    );

    session.set_window_focused(true);
    session.set_caret_blink(false);
    session.set_time(1000 + 9 * BLINK_MS);
    assert_eq!(session.blink(), None, "switched off");
    assert!(!session.needs_frame());
}

#[test]
fn the_caret_blinks_at_the_period_the_window_was_given() {
    let mut session = session();
    session.set_time(1000);
    click(&mut session, "name", 1000);
    session.set_window_focused(true);
    session.set_caret_blink_ms(200);
    assert_eq!(session.blink(), Some(1200));
    session.set_time(1200);
    assert_eq!(session.blink(), Some(1400));
}

#[test]
fn the_pointer_is_a_text_cursor_over_a_field_that_can_be_edited() {
    let mut session = session();
    assert_eq!(session.cursor(), Cursor::Arrow);
    let (x, y) = center(&mut session, "name");
    session.pointer_moved(x, y);
    assert_eq!(session.cursor(), Cursor::Text);
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y);
    assert_eq!(session.cursor(), Cursor::Arrow);
    session.pointer_moved(x, y);
    session.pointer_left();
    assert_eq!(session.cursor(), Cursor::Arrow);
}

#[test]
fn the_button_going_down_on_a_control_gives_it_the_focus_before_any_release() {
    let mut session = session();
    let (x, y) = center(&mut session, "slow");
    session.pointer_moved(x, y);
    session.button(true, 1000);
    assert_eq!(session.harness().runtime().ui().focus, Some("slow".into()));
    let (x, y) = center(&mut session, "count");
    session.pointer_moved(x, y + 200.0);
    session.button(false, 1100);
    assert_eq!(
        session.harness().runtime().ui().focus,
        Some("slow".into()),
        "dragged off and released elsewhere, it keeps the focus"
    );
}
