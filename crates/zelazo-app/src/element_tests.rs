use super::*;
use crate::event::EventData;

#[test]
fn build_splits_ir_and_handlers_and_keeps_the_tree_shape() {
    let element = Element::container("root").with_children([
        Element::new("save", Role::Button)
            .on_press("save".to_owned())
            .child(Element::text("save_label", "Save")),
        Element::new("name", Role::TextInput)
            .named("Name")
            .on_submit(|text| format!("submit:{text}")),
    ]);
    let built = element.build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    assert_eq!(built.node.count(), 4);
    assert_eq!(built.node.at_idx(&[0, 0]).map(|n| n.key.as_str()), Some("save_label"));
    let save = built.node.find(&NodeKey::new("save")).unwrap();
    assert!(save.listens.contains(EventKind::Press));
    assert_eq!(built.handlers.len(), 2);
    let submit = built.handlers.get(&(NodeKey::new("name"), EventKind::Submit)).unwrap();
    assert_eq!(submit.call(&EventData::Submit("x".into())).as_deref(), Some("submit:x"));
    assert_eq!(
        submit.call(&EventData::Press),
        None,
        "a handler ignores the wrong kind of event"
    );
}

#[test]
fn a_listener_without_a_handler_and_a_handler_on_the_wrong_role_are_diagnosed() {
    let lonely = Element::<u8>::new("lonely", Role::Button).map_node(|mut node| {
        node.listens.insert(EventKind::Press);
        node
    });
    let wrong = Element::new("label", Role::Label).on_press(1u8);
    let built = Element::container("root").with_children([lonely, wrong]).build();
    let codes: Vec<Code> = built.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::ListensWithoutHandler, Code::EventNeverComes]);
    assert_eq!(
        built
            .diagnostics
            .iter()
            .next()
            .and_then(|d| d.node.as_ref())
            .map(ToString::to_string)
            .as_deref(),
        Some("root/lonely")
    );
}

#[test]
fn the_hint_of_a_handler_on_the_wrong_role_names_the_roles_that_accept_the_event() {
    let built = Element::new("note", Role::Label).on_change(|_| 1u8).build();
    let hint = built.diagnostics.iter().next().and_then(|d| d.hint.clone()).unwrap();
    assert!(hint.contains("checkbox") && hint.contains("slider"), "{hint}");
    assert!(!hint.contains("label"), "{hint}");
}

#[test]
fn the_first_handler_of_a_key_and_event_wins() {
    let built = Element::container("root")
        .with_children([
            Element::new("a", Role::Button).on_press(1),
            Element::new("a", Role::Button).on_press(2),
        ])
        .build();
    assert_eq!(
        built
            .handlers
            .get(&(NodeKey::new("a"), EventKind::Press))
            .unwrap()
            .call(&EventData::Press),
        Some(1)
    );
}

#[test]
fn deep_views_do_not_overflow_the_stack() {
    let mut element = Element::<u8>::container("leaf");
    for depth in 0..5000 {
        element = Element::container(format!("n{depth}")).child(element);
    }
    let built = element.build();
    assert_eq!(built.node.count(), 5001);
    std::mem::forget(built);
}

#[test]
fn a_key_added_to_a_node_leaves_it_the_keys_it_had() {
    use crate::event::{EventData, Key, Modifiers};
    let list = Element::<u8>::container("list")
        .on_key(|key, _| match key {
            Key::Down => Some(1),
            Key::Delete => Some(2),
            _ => None,
        })
        .on_key(|key, _| (key == Key::Delete).then_some(3))
        .map(|msg| msg * 10);
    let built = list.build();
    let handler = built.handlers.get(&(NodeKey::new("list"), EventKind::Key)).unwrap();
    let told = |key| {
        handler.call(&EventData::Key {
            key,
            modifiers: Modifiers::NONE,
        })
    };
    assert_eq!([Key::Down, Key::Delete, Key::Up].map(told), [Some(10), Some(30), None]);
}

#[test]
fn a_switch_without_a_handler_does_not_have_the_whole_view_checked() {
    let card = Element::<u8>::container("card").carries();
    let zoomed = Element::container("zoomed").wheel_zooms();
    let text = Element::container("text").drag_scrolls_at_edges();
    let page = Element::container("page").with_children([card, zoomed, text]);
    assert!(!page.descendants.suspect);
    assert!(page.build().diagnostics.is_empty());
}

#[test]
fn where_it_is_scrolled_is_never_told_by_a_node_that_does_not_scroll() {
    let codes = |overflow| {
        let map = Element::<u8>::new("map", Role::ScrollView)
            .layout(LayoutStyle {
                overflow_y: overflow,
                ..LayoutStyle::default()
            })
            .on_scroll(|_, _| 1);
        let built = map.build();
        built.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>()
    };
    assert_eq!(codes(Overflow::Visible), [Code::EventNeverComes]);
    assert_eq!(codes(Overflow::Clip), [Code::EventNeverComes]);
    assert_eq!(codes(Overflow::Scroll), []);
    assert_eq!(codes(Overflow::ScrollHidden), []);
}
