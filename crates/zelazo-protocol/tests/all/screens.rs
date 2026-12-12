use serde_json::{Value, json};
use zelazo_layout::Rect;
use zelazo_protocol::{INVALID_PARAMS, NO_SUCH_SCREEN, NO_WINDOW_FRAME, Server, WindowFrame};
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Command, DisplayList, Op, Part, Radii};
use zelazo_test::{Harness, Registry, ScreenCase};
use zelazo_theme::Color;

use crate::common::{Form, error_code, result, rpc, server};

fn server_with_screens() -> Server<Form> {
    let mut registry = Registry::new();
    registry
        .add(ScreenCase::new("form", "default", |theme, window| {
            Harness::new(Form::default()).theme(theme).size(window.0, window.1)
        }))
        .expect("a fresh registry accepts the screen");
    server().with_registry(registry)
}

#[test]
fn screens_lists_the_registered_states_and_photographs_one_without_touching_the_app() {
    let mut s = server_with_screens();
    let list = result(&mut s, "screens", json!({}));
    assert_eq!(list, json!({"list": [{"screen": "form", "state": "default"}]}));

    let before = result(&mut s, "log", Value::Null);
    let shot = result(&mut s, "screens", json!({"screen": "form", "state": "default"}));
    let shot = shot.get("shot").expect("a shot");
    assert_eq!(shot.get("theme"), Some(&json!("dark")));
    assert_eq!(shot.pointer("/png/mime"), Some(&json!("image/png")));
    assert_eq!(shot.pointer("/tree/format"), Some(&json!(1)));
    assert_eq!(result(&mut s, "log", Value::Null), before);
}

#[test]
fn screens_reports_unknown_states_and_half_given_names() {
    let mut s = server_with_screens();
    let unknown = rpc(&mut s, "screens", json!({"screen": "form", "state": "nope"}));
    assert_eq!(error_code(&unknown), NO_SUCH_SCREEN);
    let half = rpc(&mut s, "screens", json!({"screen": "form"}));
    assert_eq!(error_code(&half), INVALID_PARAMS);
}

#[test]
fn a_screenshot_of_the_window_is_what_its_renderer_drew_with_its_distance_from_the_reference() {
    let mut s = server();
    let headless = rpc(&mut s, "screenshot", json!({"source": "window"}));
    assert_eq!(error_code(&headless), NO_WINDOW_FRAME);
    assert_eq!(headless.pointer("/error/data/kind"), Some(&json!("no_window_frame")));

    let reference = s.harness_mut().frame().unwrap().clone();
    let rect = s.harness_mut().rect("save").unwrap();
    let mut drawn = reference.data().to_vec();
    let inside = ((rect.y as usize + 2) * 320 + rect.x as usize + 2) * 4;
    let outside = 4 * (320 * 239 + 319);
    drawn[inside] = drawn[inside].wrapping_add(128);
    drawn[outside + 1] ^= 1;
    s.set_window_frame(Some(Ok(drawn_frame(Frame::from_rgba(320, 240, drawn).unwrap()))));

    let whole = result(&mut s, "screenshot", json!({"source": "window"}));
    assert_eq!(
        whole.get("reference"),
        Some(&json!({"differing_pixels": 2, "visible_pixels": 1, "max_delta": 128}))
    );
    assert_eq!(
        (whole["width"].as_u64(), whole["height"].as_u64()),
        (Some(320), Some(240))
    );
    let node = result(
        &mut s,
        "screenshot",
        json!({"source": "window", "target": {"key": "save"}}),
    );
    assert_eq!(
        node.get("reference"),
        Some(&json!({"differing_pixels": 1, "visible_pixels": 1, "max_delta": 128})),
        "only the part asked for is compared"
    );
    assert_ne!(
        node["data_base64"],
        result(&mut s, "screenshot", json!({"target": {"key": "save"}}))["data_base64"],
        "the picture is the window's"
    );
    let plain = result(&mut s, "screenshot", json!({"source": "reference"}));
    assert!(plain.get("reference").is_none(), "{plain}");
    let overlaid = result(&mut s, "screenshot", json!({"source": "window", "overlay": true}));
    assert_eq!(
        overlaid.get("reference"),
        whole.get("reference"),
        "the distance is of the window's pixels under the overlay"
    );
    assert_ne!(
        overlaid["data_base64"], whole["data_base64"],
        "the panel is drawn over the picture"
    );
    let over_reference = rpc(&mut s, "screenshot", json!({"source": "reference", "overlay": true}));
    assert_eq!(error_code(&over_reference), INVALID_PARAMS);

    s.set_window_frame(Some(Ok(drawn_frame(Frame::new(100, 50).unwrap()))));
    let resizing = rpc(&mut s, "screenshot", json!({"source": "window"}));
    assert_eq!(error_code(&resizing), NO_WINDOW_FRAME);
    s.set_window_frame(Some(Err("the window shows the reference frame".to_owned())));
    let refused = rpc(&mut s, "screenshot", json!({"source": "window"}));
    assert_eq!(error_code(&refused), NO_WINDOW_FRAME);
    assert_eq!(
        refused.pointer("/error/message"),
        Some(&json!("the window shows the reference frame"))
    );
}

fn drawn_frame(picture: Frame) -> WindowFrame {
    let panel = Command::new(
        "overlay.panel".into(),
        Part::Fill,
        None,
        Op::Fill {
            rect: Rect::new(10.0, 10.0, 40.0, 20.0),
            radii: Radii::ZERO,
            color: Color::rgba(255, 0, 255, 200),
        },
    );
    WindowFrame {
        picture,
        overlay: DisplayList {
            commands: vec![std::sync::Arc::new(panel)],
        },
        drawn_from: None,
    }
}
