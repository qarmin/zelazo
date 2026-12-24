use zelazo_app::EventData;
use zelazo_ir::{EventKind, NodeKey};

use super::*;

const RANGE: RangeInclusive<i64> = 1..=10;

#[test]
fn steps_stop_at_the_ends_and_a_draft_becomes_the_value_once_it_reads_in_range() {
    let mut state = SpinBoxState::new(9);
    assert_eq!(state.apply(SpinInput::Step(1), &RANGE, 1), Some(10));
    assert_eq!(state.apply(SpinInput::Step(1), &RANGE, 1), None, "at the end");
    assert_eq!(state.text, "10");
    assert_eq!(state.apply(SpinInput::Text(String::new()), &RANGE, 1), None);
    assert!(!state.is_valid(&RANGE), "an empty draft");
    assert_eq!((state.value, state.text.as_str()), (10, ""));
    assert_eq!(
        state.apply(SpinInput::Text("42".into()), &RANGE, 1),
        None,
        "out of range"
    );
    assert_eq!(state.apply(SpinInput::Text(" 4".into()), &RANGE, 1), Some(4));
    assert!(state.is_valid(&RANGE));
    assert_eq!(state.apply(SpinInput::Step(-1), &RANGE, 5), Some(1));
    assert_eq!(state.text, "1", "a step writes the value back over the draft");
}

#[test]
fn the_buttons_step_and_the_one_at_an_end_is_disabled() {
    let cx = ViewCx::default();
    let state = SpinBoxState::new(1);
    let built = spin_box(&cx, "copies", "Copies", &state, RANGE)
        .build(|input| input)
        .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let node = |key: &str| built.node.find(&NodeKey::new(key)).unwrap();
    assert!(node("copies-down").state.disabled);
    assert!(!node("copies-up").state.disabled);
    let pressed = built
        .handlers
        .get(&(NodeKey::new("copies-up"), EventKind::Press))
        .and_then(|handler| handler.call(&EventData::Press));
    assert_eq!(pressed, Some(SpinInput::Step(1)));
    let key = |key: Key| {
        built
            .handlers
            .get(&(NodeKey::new("copies-field"), EventKind::Key))
            .and_then(|handler| {
                handler.call(&EventData::Key {
                    key,
                    modifiers: zelazo_app::Modifiers::NONE,
                })
            })
    };
    assert_eq!((key(Key::Down), key(Key::Left)), (Some(SpinInput::Step(-1)), None));
    assert_eq!(built.node.role, Role::Group);
}

#[test]
fn a_draft_out_of_range_shows_the_field_invalid() {
    let cx = ViewCx::default();
    let state = SpinBoxState {
        value: 3,
        text: "300".to_owned(),
    };
    let built = spin_box(&cx, "s", "S", &state, RANGE).build(|input| input).build();
    assert!(built.node.find(&NodeKey::new("s-field")).unwrap().state.invalid);
}

#[test]
fn a_reversed_range_holds_its_start_alone() {
    let mut state = SpinBoxState::new(3);
    #[expect(
        clippy::reversed_empty_ranges,
        reason = "what an application can come to with computed ends"
    )]
    let reversed = 5..=1;
    assert_eq!(state.apply(SpinInput::Step(1), &reversed, 1), Some(5));
}
