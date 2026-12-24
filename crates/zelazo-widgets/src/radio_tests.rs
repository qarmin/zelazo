use zelazo_app::EventData;
use zelazo_ir::{Node, WritingDirection};

use super::*;

fn built<Msg: Clone>(element: Element<Msg>) -> zelazo_app::Built<Msg> {
    let built = element.build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    built
}

fn press<Msg: Clone>(built: &zelazo_app::Built<Msg>, key: &str) -> Option<Msg> {
    built
        .handlers
        .get(&(NodeKey::new(key), EventKind::Press))
        .and_then(|handler| handler.call(&EventData::Press))
}

fn checked(node: &Node, key: &str) -> Option<CheckState> {
    node.find(&NodeKey::new(key)).and_then(|option| option.state.checked)
}

#[test]
fn a_group_marks_the_chosen_option_and_pressing_any_sends_its_index() {
    let cx = ViewCx::default();
    let group = built(radio_group(&cx, "size", "Size", ["Small", "Medium", "Large"], Some(1)).on_select(|index| index));
    assert_eq!(group.node.role, Role::RadioGroup);
    assert_eq!(group.node.name, Some("Size".into()));
    let states: Vec<_> = (0..3)
        .map(|index| checked(&group.node, &format!("size-{index}")))
        .collect();
    assert_eq!(
        states,
        [Some(CheckState::Off), Some(CheckState::On), Some(CheckState::Off)]
    );
    assert_eq!(
        (
            press(&group, "size-0"),
            press(&group, "size-1"),
            press(&group, "size-2")
        ),
        (Some(0), Some(1), Some(2))
    );
    let option = group.node.find(&NodeKey::new("size-2")).unwrap();
    assert_eq!(
        (option.role, option.name.clone()),
        (Role::RadioButton, Some("Large".into()))
    );
}

#[test]
fn only_the_chosen_option_has_a_dot_and_nothing_is_chosen_without_a_selection() {
    let cx = ViewCx::default();
    let none = built(radio_group(&cx, "g", "G", ["A", "B"], None).on_select(|index| index)).node;
    assert!((0..2).all(|index| checked(&none, &format!("g-{index}")) == Some(CheckState::Off)));
    assert!(none.find(&NodeKey::new("g-0-dot")).is_none() && none.find(&NodeKey::new("g-1-dot")).is_none());
    let chosen = built(radio_group(&cx, "g", "G", ["A", "B"], Some(0)).on_select(|index| index)).node;
    assert!(chosen.find(&NodeKey::new("g-0-dot")).is_some() && chosen.find(&NodeKey::new("g-1-dot")).is_none());
    let ring = chosen
        .find(&NodeKey::new("g-0-circle"))
        .and_then(|circle| circle.style.border.as_ref())
        .map(|token| token.as_str().to_owned());
    assert_eq!(ring.as_deref(), Some(color::ACCENT));
}

#[test]
fn a_disabled_group_disables_and_mutes_every_option() {
    let cx = ViewCx::default();
    let group = built(
        radio_group(&cx, "g", "G", ["A", "B"], Some(1))
            .disabled(true)
            .on_select(|index| index),
    )
    .node;
    for index in 0..2 {
        let option = group.find(&NodeKey::new(format!("g-{index}"))).unwrap();
        assert!(option.state.disabled);
        let label = group.find(&NodeKey::new(format!("g-{index}-label"))).unwrap();
        assert!(
            label.style.foreground.is_none(),
            "the theme's on_surface-disabled mutes it"
        );
    }
    let dot = group.find(&NodeKey::new("g-1-dot")).unwrap();
    assert_eq!(
        dot.style.fill.as_ref().map(zelazo_ir::Token::as_str),
        Some(color::ON_SURFACE_MUTED)
    );
}

#[test]
fn a_horizontal_group_lays_its_options_in_a_row() {
    let cx = ViewCx::default();
    let column = built(radio_group(&cx, "g", "G", ["A", "B"], None).on_select(|index| index)).node;
    let row = built(
        radio_group(&cx, "g", "G", ["A", "B"], None)
            .horizontal()
            .on_select(|index| index),
    )
    .node;
    assert_eq!(
        (column.layout.direction, row.layout.direction),
        (FlexDirection::Column, FlexDirection::Row)
    );
    assert_eq!((column.layout.wrap, row.layout.wrap), (false, true));
    let arabic = built(cx.directed(WritingDirection::Rtl, |cx| {
        radio_group(cx, "g", "G", ["A", "B"], None)
            .horizontal()
            .on_select(|index| index)
    }))
    .node;
    assert_eq!(arabic.layout.direction, FlexDirection::RowReverse);
}

#[test]
fn a_lone_radio_sends_its_message() {
    let cx = ViewCx::default();
    let lone = built(radio(&cx, "r", "Option", false).on_select("chosen"));
    assert_eq!(press(&lone, "r"), Some("chosen"));
    assert_eq!(lone.node.state.checked, Some(CheckState::Off));
}
