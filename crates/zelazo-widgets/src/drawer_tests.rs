use zelazo_ir::NodeKey;

use super::*;

#[test]
fn a_drag_past_a_third_opens_or_closes_and_a_shorter_one_leaves_it() {
    let mut left = DrawerState::new(DrawerSide::Left, 300.0);
    left.apply(DrawerInput::Dragged(60.0));
    assert!((left.shown() - 0.2).abs() < 1e-6, "pulled 60 of 300 out");
    assert_eq!(left.apply(DrawerInput::Released), None, "back");
    assert!(left.shown() < f32::EPSILON);
    left.apply(DrawerInput::Dragged(200.0));
    left.apply(DrawerInput::Dragged(400.0));
    assert!((left.shown() - 1.0).abs() < 1e-6, "no further than its width");
    assert_eq!(left.apply(DrawerInput::Released), Some(true));
    left.apply(DrawerInput::Dragged(-120.0));
    assert!((left.shown() - 0.6).abs() < 1e-6);
    assert_eq!(left.apply(DrawerInput::Released), Some(false));
    let mut right = DrawerState::new(DrawerSide::Right, 300.0);
    right.apply(DrawerInput::Dragged(150.0));
    assert!(
        right.shown() < f32::EPSILON,
        "rightwards pushes a right drawer outwards"
    );
    right.apply(DrawerInput::Dragged(-150.0));
    assert_eq!(right.apply(DrawerInput::Released), Some(true));
    assert_eq!(
        right.apply(DrawerInput::Released),
        None,
        "a release without a drag changes nothing"
    );
    assert_eq!(right.apply(DrawerInput::Toggle), Some(false));
}

#[test]
fn an_open_drawer_is_a_modal_host_with_a_scrim_and_a_named_panel() {
    let mut state = DrawerState::new(DrawerSide::Right, 280.0);
    assert!(
        drawer::<DrawerInput>("nav", "Navigation", state, |input| input)
            .build(Element::container("menu"))
            .is_none()
    );
    let edge = drawer("nav", "Navigation", state, |input| input)
        .edge(16.0)
        .build(Element::container("menu"));
    assert_eq!(edge.expect("the edge strip").build().node.key.as_str(), "nav-edge");
    state.apply(DrawerInput::Open);
    let built = drawer("nav", "Navigation", state, |input| input)
        .build(Element::container("menu"))
        .expect("the drawer")
        .build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    assert_eq!((built.node.key.as_str(), built.node.layer), ("nav", Layer::Modal));
    let children: Vec<&str> = built.node.children.iter().map(|child| child.key.as_str()).collect();
    assert_eq!(children, ["nav-scrim", "nav-panel"]);
    let panel = built.node.find(&NodeKey::new("nav-panel")).expect("the panel");
    assert_eq!(
        (panel.role, panel.name.clone()),
        (Role::Dialog, Some("Navigation".into()))
    );
    assert_eq!((panel.layout.inset.left, panel.layout.inset.right), (None, Some(0.0)));
}
