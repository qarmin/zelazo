use super::*;

#[test]
fn every_payload_maps_to_its_kind() {
    assert_eq!(EventData::Press.kind(), EventKind::Press);
    assert_eq!(EventData::Change(Value::Number(1.0)).kind(), EventKind::Change);
    assert_eq!(EventData::Submit(String::new()).kind(), EventKind::Submit);
    assert_eq!(EventData::Scroll { x: 0.0, y: 1.0 }.kind(), EventKind::Scroll);
    assert_eq!(EventData::Drag(DragMove::default()).kind(), EventKind::Drag);
}

#[test]
fn handlers_call_through_to_a_message() {
    let fixed = Handler::Fixed(7);
    assert_eq!(fixed.call(&EventData::Press), Some(7));
    let mapped: Handler<String> = Handler::Map(Arc::new(|data| Some(format!("{:?}", data.kind()))));
    assert_eq!(mapped.call(&EventData::Blur), Some("Blur".to_owned()));
    let picky: Handler<u8> = Handler::Map(Arc::new(|data| matches!(data, EventData::Press).then_some(1)));
    assert_eq!(picky.call(&EventData::Blur), None);
}

#[test]
fn roles_accept_only_the_events_they_can_produce() {
    assert!(role_accepts(Role::Button, EventKind::Press));
    assert!(!role_accepts(Role::Label, EventKind::Press));
    assert!(role_accepts(Role::Slider, EventKind::Change));
    assert!(!role_accepts(Role::Button, EventKind::Change));
    assert!(role_accepts(Role::TextInput, EventKind::Submit));
    assert!(!role_accepts(Role::Checkbox, EventKind::Submit));
    assert!(role_accepts(Role::ScrollView, EventKind::Scroll));
    assert!(
        role_accepts(Role::Slider, EventKind::Scroll),
        "a scrub bar takes the wheel"
    );
    assert!(!role_accepts(Role::Button, EventKind::Scroll));
}
