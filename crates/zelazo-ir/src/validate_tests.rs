use super::*;
use crate::{
    changes::TreeChanges,
    diagnostic::Severity,
    key::WindowId,
    layout::{Dimension, LayoutStyle},
    role::Role,
    state::{CheckState, State, Value},
};

fn codes(root: Node) -> Vec<Code> {
    validate(&Document::single(root)).into_iter().map(|d| d.code).collect()
}

#[test]
fn a_well_formed_form_has_no_diagnostics() {
    let root = Node::container("root").with_children([
        Node::new("ok", Role::Button).child(Node::text("ok_label", "OK")),
        Node::new("name", Role::TextInput).named("Name"),
        Node::new("dark", Role::Switch).named("Dark").state(State {
            checked: Some(CheckState::Off),
            ..State::default()
        }),
        Node::new("volume", Role::Slider).named("Volume").state(State {
            value: Some(Value::Number(0.5)),
            ..State::default()
        }),
    ]);
    assert!(validate(&Document::single(root)).is_empty());
}

#[test]
fn duplicate_and_invalid_keys_are_reported_with_the_first_use() {
    let root =
        Node::container("root").with_children([Node::container("a"), Node::container("a"), Node::container("b c")]);
    let found = validate(&Document::single(root));
    assert_eq!(
        found.iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::InvalidKey, Code::DuplicateKey]
    );
    let duplicate = found.iter().find(|d| d.code == Code::DuplicateKey).unwrap();
    assert!(duplicate.message.contains("root/a"), "{}", duplicate.message);
    assert_eq!(duplicate.node.as_ref().unwrap().idx(), &[1]);
    let invalid = found.iter().find(|d| d.code == Code::InvalidKey).unwrap();
    assert_eq!(invalid.node.as_ref().unwrap().to_string(), "root/b c");
    assert_eq!(invalid.node.as_ref().unwrap().idx(), &[2]);
    let root =
        Node::container("root").with_children([Node::container("a"), Node::container("a"), Node::container("ł")]);
    let codes: Vec<Code> = validate_tree_with(&root, KeyUniqueness::Known)
        .iter()
        .map(|d| d.code)
        .collect();
    assert_eq!(codes, [Code::InvalidKey]);
}

#[test]
fn leaf_nodes_with_children_are_errors() {
    let root = Node::container("root").child(Node::text("t", "x").child(Node::container("inner")));
    assert_eq!(codes(root), [Code::LeafHasChildren]);
}

#[test]
fn missing_names_states_and_values_are_warnings() {
    let root = Node::container("root").with_children([
        Node::new("empty_button", Role::Button),
        Node::new("blank_name", Role::TextInput).named("  "),
        Node::new("check", Role::Checkbox).named("Check"),
        Node::new("bar", Role::ProgressBar),
    ]);
    let found = validate(&Document::single(root));
    assert_eq!(
        found.iter().map(|d| d.code).collect::<Vec<_>>(),
        [
            Code::MissingName,
            Code::MissingName,
            Code::MissingChecked,
            Code::MissingValue
        ]
    );
    assert_eq!(found.worst(), Some(Severity::Warning));
}

#[test]
fn a_busy_progress_bar_needs_no_value_and_a_busy_slider_still_does() {
    let busy = State {
        busy: true,
        ..State::default()
    };
    let bar = Node::new("bar", Role::ProgressBar).named("Loading").state(busy.clone());
    assert!(codes(Node::container("root").child(bar)).is_empty());
    let slider = Node::new("slider", Role::Slider).named("Volume").state(busy);
    assert_eq!(codes(Node::container("root").child(slider)), [Code::MissingValue]);
}

#[test]
fn a_button_may_take_its_name_from_a_nested_label() {
    let nested = Node::new("b", Role::Button).child(Node::container("row").child(Node::text("l", "Save")));
    assert!(codes(Node::container("root").child(nested)).is_empty());
    let blank = Node::new("b", Role::Button).child(Node::text("l", " "));
    assert_eq!(codes(Node::container("root").child(blank)), [Code::MissingName]);
}

#[test]
fn a_text_node_with_a_named_role_is_named_by_its_own_text() {
    let mut link = Node::text("l", "Licence");
    link.role = Role::Link;
    assert!(codes(Node::container("root").child(link)).is_empty());
    let mut blank = Node::text("l", " ");
    blank.role = Role::Link;
    assert_eq!(codes(Node::container("root").child(blank)), [Code::MissingName]);
}

#[test]
fn non_finite_numbers_are_errors() {
    let bad_layout = LayoutStyle {
        size: crate::layout::Size {
            width: Dimension::Px(f32::NAN),
            height: Dimension::Auto,
        },
        ..LayoutStyle::default()
    };
    let bad_value = State {
        value: Some(Value::Number(f64::INFINITY)),
        ..State::default()
    };
    let root = Node::container("root").with_children([
        Node::container("l").layout(bad_layout),
        Node::new("s", Role::Slider).named("S").state(bad_value),
    ]);
    assert_eq!(codes(root), [Code::NonFiniteNumber, Code::NonFiniteNumber]);
}

#[test]
fn depth_limit_is_reported_once_and_documents_at_the_limit_round_trip() {
    let chain = |levels: usize| {
        (0..levels).fold(Node::container("leaf"), |inner, i| {
            Node::container(format!("n{i}")).child(inner)
        })
    };
    let at_limit = Document::single(chain(MAX_DEPTH));
    assert!(validate(&at_limit).is_empty());
    let json = at_limit.to_json().unwrap();
    assert_eq!(Document::from_json(&json).unwrap(), at_limit);
    assert_eq!(codes(chain(MAX_DEPTH + 5)), [Code::TreeTooDeep]);
}

#[test]
fn window_level_problems() {
    let empty = Document::new(Vec::new());
    assert_eq!(
        validate(&empty).iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::NoWindows]
    );
    let window = |id| Window {
        id: WindowId(id),
        title: None,
        root: Node::container("root"),
    };
    let duplicated = Document::new(vec![window(1), window(1), window(2)]);
    assert_eq!(
        validate(&duplicated).iter().map(|d| d.code).collect::<Vec<_>>(),
        [Code::DuplicateWindow]
    );
    let wrong_format = Document {
        format: 7,
        ..Document::single(Node::container("root"))
    };
    assert!(validate(&wrong_format).has(Code::UnsupportedFormat));
}

#[test]
fn keys_may_repeat_across_windows() {
    let window = |id| Window {
        id: WindowId(id),
        title: None,
        root: Node::container("root"),
    };
    assert!(validate(&Document::new(vec![window(1), window(2)])).is_empty());
}

#[test]
fn opacity_over_a_hundred_and_a_gradient_without_a_real_angle_are_reported() {
    let mut faded = Node::container("faded");
    faded.style.effects.opacity = Some(140);
    let mut shaded = Node::gradient_through("shaded", vec!["#000".into(), "#fff".into()], f32::NAN);
    shaded.style.effects.opacity = Some(100);
    let root = Node::container("root").child(faded).child(shaded);
    assert_eq!(codes(root), [Code::OutOfRange, Code::NonFiniteNumber]);
}

/// The check of `tree` with what a layout knows: the pre-order and every node's parent in it.
fn check_changed(tree: &Node, changes: &TreeChanges) -> Diagnostics {
    let sources = tree.preorder(0);
    let mut parents = vec![None; sources.len()];
    let mut order = 0;
    let mut open: Vec<usize> = Vec::new();
    tree.visit_indexed(|_, idx| {
        open.truncate(idx.len());
        if let Some(slot) = parents.get_mut(order) {
            *slot = open.last().copied();
        }
        open.push(order);
        order += 1;
    });
    validate_changed(
        &sources,
        |index| parents.get(index).copied().flatten(),
        changes.marks(sources.len()),
    )
}

#[test]
fn checking_only_what_changed_finds_what_the_whole_check_finds() {
    let page = |label: &str, key: &str, opacity: u8| {
        let mut faded = Node::container("faded");
        faded.style.effects.opacity = Some(opacity);
        Node::container("root").with_children([
            Node::new("save", Role::Button).child(Node::container("inner").child(Node::text("save-label", label))),
            Node::container("box").with_children([Node::text(key, "text"), faded]),
        ])
    };
    let clean = page("Save", "plain", 100);
    assert!(validate_tree(&clean).is_empty());
    let unchanged = TreeChanges::between(&clean, &page("Save", "plain", 100));
    assert!(check_changed(&clean, &unchanged).is_empty());
    // A name that came from a text two levels down, a key and a number: each wrong in its own frame, then all.
    let broken = [
        page(" ", "plain", 100),
        page("Save", "not plain", 100),
        page("Save", "plain", 101),
        page("", "a b", 200),
    ];
    for tree in broken {
        let whole = validate_tree(&tree);
        assert!(!whole.is_empty());
        let changes = TreeChanges::between(&clean, &tree);
        assert_eq!(check_changed(&tree, &changes), whole);
    }
}

#[test]
fn limits_have_finite_ends_in_order_or_none() {
    let slider = |min, max| {
        Node::new("s", Role::Slider).named("S").state(State {
            value: Some(Value::Number(1.0)),
            extent: Some(Box::new(crate::Extent::Number(crate::Limits { min, max, step: None }))),
            ..State::default()
        })
    };
    assert_eq!(codes(slider(Some(0.0), None)), []);
    assert_eq!(codes(slider(Some(0.0), Some(f64::INFINITY))), [Code::NonFiniteNumber]);
    assert_eq!(codes(slider(Some(2.0), Some(0.0))), [Code::OutOfRange]);
    let open = crate::Limits::new(f64::NEG_INFINITY, 5.0, 0.0);
    assert_eq!((open.min, open.max, open.step), (None, Some(5.0), None));
}

#[test]
fn an_item_away_from_what_holds_such_items_is_reported() {
    let item = |role| Node::new("item", role).named("Item");
    let inside = |holder, role| {
        let between = Node::container("between").child(item(role));
        codes(Node::container("root").child(Node::new("holder", holder).child(between)))
    };
    let pairs = [
        (Role::List, Role::ListItem),
        (Role::TabList, Role::Tab),
        (Role::Menu, Role::MenuItem),
        (Role::MenuBar, Role::MenuItem),
        (Role::Tree, Role::TreeItem),
        (Role::Table, Role::Row),
    ];
    for (holder, role) in pairs {
        assert_eq!(inside(holder, role), [], "{role:?} in {holder:?}");
        assert_eq!(inside(Role::Group, role), [Code::RoleOutOfPlace], "{role:?}");
    }
    assert_eq!(inside(Role::Table, Role::Cell), [Code::RoleOutOfPlace], "no row");
    assert_eq!(
        codes(item(Role::ListItem)),
        [Code::RoleOutOfPlace],
        "nothing above the root"
    );
}

#[test]
fn an_item_is_reported_when_only_what_held_it_changed() {
    let page = |holder| {
        let items = ["a", "b"].map(|key| Node::new(key, Role::ListItem).child(Node::text(format!("{key}-text"), key)));
        let holder = Node::new("holder", holder).child(Node::container("rows").with_children(items));
        Node::container("root").child(holder)
    };
    let (clean, broken) = (page(Role::List), page(Role::Group));
    assert!(validate_tree(&clean).is_empty());
    let whole = validate_tree(&broken);
    assert_eq!(whole.iter().count(), 2);
    assert_eq!(check_changed(&broken, &TreeChanges::between(&clean, &broken)), whole);
}
