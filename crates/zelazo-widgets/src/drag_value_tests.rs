use zelazo_app::{Built, EventData};
use zelazo_ir::EventKind;

use super::*;

fn built(state: &NumberState, spec: &NumberSpec, disabled: bool) -> Built<NumberInput> {
    let cx = ViewCx::default();
    let built = drag_value(&cx, "n", "Width", state, spec)
        .disabled(disabled)
        .build(|input| input)
        .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built
}

fn key(built: &Built<NumberInput>, key: Key, modifiers: Modifiers) -> Option<NumberInput> {
    built
        .handlers
        .get(&(NodeKey::new("n"), EventKind::Key))
        .and_then(|handler| handler.call(&EventData::Key { key, modifiers }))
}

#[test]
fn the_number_shows_with_its_units_and_is_a_spin_button_with_a_value() {
    let spec = NumberSpec::new(0.0..=10.0).step(0.5).suffix(" mm");
    let built = built(&NumberState::new(2.5), &spec, false);
    assert_eq!(built.node.role, Role::SpinButton);
    assert_eq!(built.node.state.value, Some(Value::Number(2.5)));
    let text = built.node.find(&NodeKey::new("n-text")).unwrap();
    assert!(
        matches!(&text.kind, zelazo_ir::Primitive::Text(zelazo_ir::TextContent::Literal(text)) if text == "2.5 mm")
    );
}

#[test]
fn keys_step_the_number_and_a_digit_opens_it() {
    let built = built(&NumberState::new(2.0), &NumberSpec::new(0.0..=10.0), false);
    let plain = |pressed| key(&built, pressed, Modifiers::NONE);
    assert_eq!(plain(Key::Up), Some(NumberInput::Step(1)));
    assert_eq!(plain(Key::PageDown), Some(NumberInput::Step(-10)));
    assert_eq!(plain(Key::Home), Some(NumberInput::End(false)));
    assert_eq!(plain(Key::Char('4')), Some(NumberInput::Type('4')));
    assert_eq!(plain(Key::Char('-')), Some(NumberInput::Type('-')));
    assert_eq!((plain(Key::Char('q')), plain(Key::Left)), (None, None));
    assert_eq!(key(&built, Key::Char('4'), Modifiers::CTRL), None, "a shortcut");
}

#[test]
fn an_open_number_is_a_field_that_shows_a_draft_it_cannot_read_as_invalid() {
    let spec = NumberSpec::new(0.0..=10.0);
    let mut state = NumberState::new(2.0);
    state.apply(NumberInput::Edit, &spec);
    let open = built(&state, &spec, false);
    assert_eq!((open.node.role, open.node.state.invalid), (Role::TextInput, false));
    assert_eq!(key(&open, Key::Escape, Modifiers::NONE), Some(NumberInput::Cancel));
    assert_eq!(key(&open, Key::Home, Modifiers::NONE), None, "the caret's");
    state.apply(NumberInput::Text("two".into()), &spec);
    assert!(built(&state, &spec, false).node.state.invalid);
    assert_eq!(
        built(&state, &spec, true).node.role,
        Role::SpinButton,
        "disabled is never open"
    );
}
