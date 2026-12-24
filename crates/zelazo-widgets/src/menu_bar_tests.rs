use super::*;

#[test]
fn a_title_toggles_its_menu_and_hover_and_the_arrows_move_only_while_one_is_open() {
    let mut state = MenuBarState::default();
    state.apply(MenuBarInput::Hover { menu: 1, over: true }, 3);
    assert_eq!(state.open, None, "hovering opens nothing while all are closed");
    state.apply(MenuBarInput::Toggle(0), 3);
    assert_eq!(state.open, Some(0));
    state.apply(MenuBarInput::Hover { menu: 2, over: true }, 3);
    assert_eq!(state.open, Some(2));
    state.apply(MenuBarInput::Step { forward: true }, 3);
    assert_eq!(state.open, Some(0), "Right past the last goes to the first");
    state.apply(MenuBarInput::Step { forward: false }, 3);
    assert_eq!(state.open, Some(2));
    state.apply(MenuBarInput::Toggle(2), 3);
    assert_eq!(state.open, None);
    state.apply(MenuBarInput::Toggle(1), 3);
    assert_eq!(state.apply(MenuBarInput::Pick { menu: 1, item: 4 }, 3), Some((1, 4)));
    assert_eq!(state.open, None);
}

#[test]
fn only_the_open_menu_is_built_and_its_title_says_so() {
    let cx = ViewCx::default();
    let menus = [Menu::new("File", ["New", "Open"]), Menu::new("Edit", ["Undo"])];
    let built = menu_bar(
        &cx,
        "bar",
        &menus,
        MenuBarState {
            open: Some(1),
            by_key: false,
        },
        |input| input,
    )
    .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let node = |key: &str| built.node.find(&zelazo_ir::NodeKey::new(key));
    assert_eq!(built.node.role, Role::MenuBar);
    assert!(node("bar-0-menu").is_none());
    assert!(node("bar-1-menu-item-0").is_some());
    assert_eq!(node("bar-1").and_then(|title| title.state.expanded), Some(true));
    assert_eq!(node("bar-0").and_then(|title| title.state.expanded), Some(false));
}
