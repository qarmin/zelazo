use zelazo_app::{Built, EventData};
use zelazo_ir::{EventKind, Node};

use super::*;

fn options() -> ComboOptions {
    ComboOptions::new(["Apple", "Pear", "Plum"])
}

fn opened(options: &ComboOptions, text: &str) -> ComboState {
    let mut state = ComboState::default();
    state.apply(ComboInput::Text(text.into()), options);
    state
}

fn built(options: &ComboOptions, state: &ComboState, change: impl Fn(ComboBox) -> ComboBox) -> Built<ComboInput> {
    let cx = ViewCx::default();
    let built = change(combo_box(&cx, "c", "Fruit", options, state))
        .build(|input| input)
        .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built
}

fn node<'a>(built: &'a Built<ComboInput>, key: &str) -> Option<&'a Node> {
    built.node.find(&NodeKey::new(key))
}

fn key(built: &Built<ComboInput>, key: Key, modifiers: Modifiers) -> Option<ComboInput> {
    built
        .handlers
        .get(&(NodeKey::new("c"), EventKind::Key))
        .and_then(|handler| handler.call(&EventData::Key { key, modifiers }))
}

#[test]
fn a_closed_box_is_a_field_that_says_it_can_expand() {
    let built = built(&options(), &ComboState::new("Pear"), |combo| combo);
    let field = node(&built, "c").unwrap();
    assert_eq!((field.role, field.state.expanded), (Role::TextInput, Some(false)));
    assert!(node(&built, "c-list").is_none());
    let arrow = node(&built, "c-arrow").unwrap();
    assert!(arrow.focusing == zelazo_ir::Focusing::Kept && !zelazo_behavior::is_focusable(arrow));
}

#[test]
fn an_open_box_lists_the_matches_and_no_match_takes_the_list_away_or_says_so() {
    let options = options();
    let open = built(&options, &opened(&options, "p"), |combo| combo);
    assert_eq!(node(&open, "c").unwrap().state.expanded, Some(true));
    assert_eq!(node(&open, "c-list").unwrap().layer, Layer::Popup);
    assert!(node(&open, "c-option-1").is_some() && node(&open, "c-option-2").is_some());

    let nothing = opened(&options, "kiwi");
    let gone = built(&options, &nothing, |combo| combo);
    assert_eq!(node(&gone, "c").unwrap().state.expanded, Some(false));
    assert!(node(&gone, "c-list").is_none());
    let said = built(&options, &nothing, |combo| combo.no_matches("No such fruit"));
    assert!(node(&said, "c-no-matches-text").is_some());
}

#[test]
fn a_disabled_box_never_shows_its_list() {
    let options = options();
    let built = built(&options, &opened(&options, "p"), |combo| combo.disabled(true));
    assert!(node(&built, "c").unwrap().state.disabled && node(&built, "c-arrow").unwrap().state.disabled);
    assert!(node(&built, "c-list").is_none());
}

#[test]
fn keys_the_box_has_no_use_for_go_on_to_others() {
    let options = options();
    let closed = built(&options, &ComboState::new("Pear"), |combo| {
        combo.placeholder("a fruit").without_arrow()
    });
    assert!(node(&closed, "c-arrow").is_none());
    let plain = |built: &Built<ComboInput>, pressed| key(built, pressed, Modifiers::NONE);
    assert_eq!(plain(&closed, Key::Down), Some(ComboInput::Move(ComboMove::Next)));
    assert_eq!(plain(&closed, Key::Escape), None, "a dialog around it closes");
    assert_eq!(plain(&closed, Key::PageDown), None);
    assert_eq!((plain(&closed, Key::Enter), plain(&closed, Key::Home)), (None, None));
    assert_eq!(key(&closed, Key::Down, Modifiers::CTRL), None);

    let open = built(&options, &opened(&options, "p"), |combo| combo);
    assert_eq!(plain(&open, Key::Escape), Some(ComboInput::Close));

    let only = options.only_options();
    let mut draft = opened(&only, "p");
    draft.apply(ComboInput::Close, &only);
    let draft = built(&only, &draft, |combo| combo);
    assert_eq!(plain(&draft, Key::Escape), Some(ComboInput::Revert));
}
