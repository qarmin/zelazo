//! The ring of the node that has the focus: where it lies, what hides it and when it gets an inner line.

use zelazo_ir::{FocusRing, Node, NodeKey, Shown, Style};
use zelazo_scene::{ChangeKind, Damage, Op, Part, diff};
use zelazo_theme::Theme;

use super::{column, fill_color, interactive, scene_with};

#[test]
fn a_node_shown_as_focused_has_the_ring_wherever_the_focus_is_unless_it_hides_the_ring() {
    let theme = Theme::dark();
    let posed = |key: &str, style: Style| {
        let mut node = interactive(key);
        node.style = Style {
            fill: node.style.fill.clone(),
            ..style
        };
        node
    };
    let tree = column([
        posed("posed", Style::default().shown_as(Shown::Focused)),
        posed(
            "quiet",
            Style::default().shown_as(Shown::Focused).focus_ring(FocusRing::Hidden),
        ),
        interactive("plain"),
    ]);
    let built = scene_with(&tree, &zelazo_ir::Interaction::default(), &theme);
    let ringed: Vec<&str> = built
        .list
        .commands
        .iter()
        .filter(|command| command.part == Part::Focus)
        .map(|command| command.key.as_str())
        .collect();
    assert_eq!(ringed, ["posed"]);
    assert_eq!(
        fill_color(&built, "posed"),
        fill_color(&built, "plain"),
        "focus changes no color"
    );
}

#[test]
fn the_focused_node_gets_a_ring_between_its_border_and_its_content_and_diff_sees_state_changes() {
    let theme = Theme::dark();
    let tree = column([interactive("go").child(Node::text("go_label", "Go"))]);
    let clicked = zelazo_ir::Interaction {
        focus: Some(NodeKey::new("go")),
        ..zelazo_ir::Interaction::default()
    };
    let without_ring = scene_with(&tree, &clicked, &theme);
    assert!(
        without_ring.list.commands.iter().all(|c| c.part != Part::Focus),
        "focus a click gave shows no ring"
    );
    let focused = zelazo_ir::Interaction {
        focus_visible: true,
        ..clicked
    };
    let with_ring = scene_with(&tree, &focused, &theme);
    let parts: Vec<(&str, Part)> = with_ring
        .list
        .commands
        .iter()
        .map(|c| (c.key.as_str(), c.part))
        .collect();
    assert_eq!(
        parts,
        [
            ("go", Part::Fill),
            ("go", Part::Border),
            ("go", Part::Focus),
            ("go_label", Part::Content)
        ]
    );
    let ring = with_ring
        .list
        .commands
        .iter()
        .find(|c| c.part == Part::Focus)
        .expect("ring");
    let Op::Stroke { width, color, .. } = ring.op else {
        panic!("not a stroke")
    };
    assert_eq!((width.to_bits(), color), (2.0f32.to_bits(), theme.color["focus_ring"]));

    let marks_itself = column([interactive("go").style(Style::default().focus_ring(FocusRing::Hidden))]);
    assert!(
        scene_with(&marks_itself, &focused, &theme)
            .list
            .commands
            .iter()
            .all(|c| c.part != Part::Focus),
        "a node that marks its own focus hides the ring"
    );

    let idle = scene_with(&tree, &zelazo_ir::Interaction::default(), &theme);
    let focus_change = diff(&idle.list, &with_ring.list);
    assert_eq!(focus_change.changes.len(), 1);
    assert_eq!(
        (focus_change.changes[0].part, focus_change.changes[0].kind),
        (Part::Focus, ChangeKind::Added)
    );
    let hovered = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("go")),
        ..zelazo_ir::Interaction::default()
    };
    let hover_change = diff(&idle.list, &scene_with(&tree, &hovered, &theme).list);
    let touched: Vec<(&str, Part)> = hover_change.changes.iter().map(|c| (c.key.as_str(), c.part)).collect();
    assert_eq!(
        touched,
        [("go", Part::Fill), ("go", Part::Border)],
        "only the hovered node recolors, its label and the rest stay"
    );
    assert!(matches!(hover_change.damage, Damage::Regions(ref regions) if regions.len() == 1));
}

#[test]
fn a_theme_draws_the_focus_ring_wider_and_out_of_the_box_with_rounder_corners() {
    let mut theme = Theme::dark();
    let tree = column([interactive("go").child(Node::text("go_label", "Go"))]);
    let focused = zelazo_ir::Interaction {
        focus: Some(NodeKey::new("go")),
        focus_visible: true,
        ..zelazo_ir::Interaction::default()
    };
    let ring = |theme: &Theme| {
        let scene = scene_with(&tree, &focused, theme);
        let found = scene
            .list
            .commands
            .iter()
            .find(|c| c.part == Part::Focus)
            .expect("ring")
            .op
            .clone();
        let Op::Stroke { rect, radii, width, .. } = found else {
            panic!("not a stroke")
        };
        (rect, radii.top_left, width)
    };
    let (edge, radius, width) = ring(&theme);
    assert_eq!(width, 2.0);
    theme.focus_ring = zelazo_theme::FocusRingLook {
        width: 3.0,
        offset: 3.5,
    };
    let (out, out_radius, out_width) = ring(&theme);
    assert_eq!(out_width, 3.0);
    assert_eq!((out.x, out.y), (edge.x - 3.5, edge.y - 3.5));
    assert_eq!((out.width, out.height), (edge.width + 7.0, edge.height + 7.0));
    assert!(radius.to_bits() == 0 || (out_radius - (radius + 3.5)).abs() < 1e-6);
}

#[test]
fn a_ring_of_the_fills_own_color_gets_an_inner_line_and_one_that_shows_does_not() {
    let focused = zelazo_ir::Interaction {
        focus: Some(NodeKey::new("go")),
        focus_visible: true,
        ..zelazo_ir::Interaction::default()
    };
    let tree = column([interactive("go")]);
    let parts_of = |theme: &Theme| -> Vec<Part> {
        scene_with(&tree, &focused, theme)
            .list
            .commands
            .iter()
            .filter(|command| matches!(command.part, Part::Focus | Part::FocusInner))
            .map(|command| command.part)
            .collect()
    };
    assert_eq!(
        parts_of(&Theme::light()),
        [Part::Focus, Part::FocusInner],
        "the light theme's ring is its accent, the fill of this node"
    );
    assert_eq!(
        parts_of(&Theme::dark()),
        [Part::Focus],
        "the dark ring differs from the accent"
    );
}
