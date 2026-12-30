use zelazo_ir::{
    Dimension, Effects, FlexDirection, FocusRing, LayoutStyle, Node, NodeKey, Role, Shown, Size, State, Style,
    TextSpan, Token,
};
use zelazo_layout::{EstimateMeasure, Layout, layout_window};
use zelazo_scene::{ChangeKind, Damage, Op, Part, diff};
use zelazo_theme::{Color, Theme};

fn with(edit: impl FnOnce(&mut LayoutStyle)) -> LayoutStyle {
    let mut style = LayoutStyle::default();
    edit(&mut style);
    style
}

fn px(width: f32, height: f32) -> Size<Dimension> {
    Size {
        width: Dimension::Px(width),
        height: Dimension::Px(height),
    }
}

fn card(key: &str, width: f32, height: f32) -> Node {
    Node::container(key)
        .layout(with(|s| {
            s.size = px(width, height);
            s.shrink = 0.0;
        }))
        .style(Style {
            fill: Some(Token::new("color.surface")),
            border: Some(Token::new("color.border")),
            radius: Some(Token::new("radius.md")),
            effects: Effects {
                elevation: Some(Token::new("elevation.low")),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        })
}

fn laid_out(root: &Node) -> Layout {
    layout_window(
        root,
        Size {
            width: 400.0,
            height: 300.0,
        },
        &EstimateMeasure::default(),
    )
}

fn column(children: impl IntoIterator<Item = Node>) -> Node {
    Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children(children)
}

fn interactive(key: &str) -> Node {
    Node::new(key, Role::Button)
        .layout(with(|s| {
            s.size = px(80.0, 30.0);
            s.shrink = 0.0;
        }))
        .style(Style {
            fill: Some(Token::new("color.accent")),
            border: Some(Token::new("color.border")),
            radius: Some(Token::new("radius.sm")),
            ..Style::default()
        })
        .listening(zelazo_ir::EventKind::Press)
}

fn fill_color(built: &zelazo_scene::Scene, key: &str) -> Color {
    let command = built
        .list
        .commands
        .iter()
        .find(|c| c.key.as_str() == key && c.part == Part::Fill)
        .unwrap_or_else(|| panic!("{key} has no fill"));
    let Op::Fill { color, .. } = command.op else {
        panic!("not a fill")
    };
    color
}

fn scene_with(root: &Node, interaction: &zelazo_ir::Interaction, theme: &Theme) -> zelazo_scene::Scene {
    let layout = laid_out(root);
    zelazo_scene::build_scene_with(root, &layout, theme, interaction)
}

#[test]
fn hover_and_pressed_swap_the_colors_of_an_interactive_node_only() {
    let theme = Theme::dark();
    let tree = column([interactive("go"), card("plain", 80.0, 30.0)]);
    let idle = scene_with(&tree, &zelazo_ir::Interaction::default(), &theme);
    assert_eq!(fill_color(&idle, "go"), theme.color["accent"]);
    let hover = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("go")),
        ..zelazo_ir::Interaction::default()
    };
    assert_eq!(
        fill_color(&scene_with(&tree, &hover, &theme), "go"),
        theme.color["accent-hover"]
    );
    let pressed = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("go")),
        pressed: Some(NodeKey::new("go")),
        ..zelazo_ir::Interaction::default()
    };
    assert_eq!(
        fill_color(&scene_with(&tree, &pressed, &theme), "go"),
        theme.color["accent-pressed"],
        "pressed wins over hover"
    );
    let over_plain = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("plain")),
        ..zelazo_ir::Interaction::default()
    };
    assert_eq!(
        fill_color(&scene_with(&tree, &over_plain, &theme), "plain"),
        theme.color["surface"],
        "a node nobody listens on does not react"
    );
    let idle = zelazo_ir::Interaction::default();
    for (shown, variant) in [(Shown::Hovered, "accent-hover"), (Shown::Pressed, "accent-pressed")] {
        let posed = column([interactive("go").style(
            Style {
                fill: Some(Token::new("color.accent")),
                ..Style::default()
            }
            .shown_as(shown),
        )]);
        assert_eq!(
            fill_color(&scene_with(&posed, &idle, &theme), "go"),
            theme.color[variant],
            "{shown:?} without the pointer"
        );
        let sample = column([card("sample", 80.0, 30.0).style(
            Style {
                fill: Some(Token::new("color.accent")),
                ..Style::default()
            }
            .shown_as(shown),
        )]);
        assert_eq!(
            fill_color(&scene_with(&sample, &idle, &theme), "sample"),
            theme.color[variant],
            "{shown:?} on a node nobody listens on"
        );
    }
}

#[test]
fn a_part_of_a_control_takes_the_colors_of_the_state_of_the_nearest_node_that_hears_the_pointer() {
    let theme = Theme::dark();
    let (accent, hover, pressed) = (
        theme.color["accent"],
        theme.color["accent-hover"],
        theme.color["accent-pressed"],
    );
    let mark = |key: &str, part: bool| {
        let style = Style {
            fill: Some(Token::new("color.accent")),
            ..Style::default()
        };
        Node::container(key)
            .layout(with(|s| {
                s.size = px(10.0, 10.0);
                s.shrink = 0.0;
            }))
            .style(if part { style.part() } else { style })
    };
    let page = |disabled: bool| {
        let mut control = interactive("control").with_children([
            mark("part", true),
            mark("plain", false),
            interactive("nested").with_children([mark("nested-part", true)]),
        ]);
        control.style.fill = None;
        control.state.disabled = disabled;
        column([control, mark("orphan", true)])
    };
    let over = |key: &str, press: bool| zelazo_ir::Interaction {
        hover: Some(NodeKey::new(key)),
        pressed: press.then(|| NodeKey::new(key)),
        ..zelazo_ir::Interaction::default()
    };
    let fills = |root: &Node, interaction: &zelazo_ir::Interaction| {
        let built = scene_with(root, interaction, &theme);
        ["part", "plain", "nested-part", "orphan"].map(|key| fill_color(&built, key))
    };
    let root = page(false);
    assert_eq!(fills(&root, &zelazo_ir::Interaction::default()), [accent; 4]);
    assert_eq!(fills(&root, &over("control", false)), [hover, accent, accent, accent]);
    assert_eq!(fills(&root, &over("control", true)), [pressed, accent, accent, accent]);
    assert_eq!(
        fills(&root, &over("nested", false)),
        [accent, accent, hover, accent],
        "the nearest one"
    );
    assert_eq!(
        fills(&root, &over("part", false)),
        [accent; 4],
        "a part hears nothing itself"
    );
    let off = theme.color["surface_variant"];
    assert_eq!(
        fills(&page(true), &over("control", true)),
        [off, off, off, accent],
        "everything inside a disabled control takes accent-disabled"
    );

    let mut posed = page(false);
    posed.children[0].style = std::mem::take(&mut posed.children[0].style).shown_as(Shown::Pressed);
    assert_eq!(
        fills(&posed, &zelazo_ir::Interaction::default()),
        [pressed, accent, accent, accent],
        "shown as pressed without the pointer"
    );
}

#[test]
fn a_disabled_node_takes_the_disabled_variant_and_a_theme_without_variants_keeps_the_base_color() {
    let theme = Theme::dark();
    let hover = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("go")),
        ..zelazo_ir::Interaction::default()
    };
    let disabled = || {
        interactive("go").state(State {
            disabled: true,
            ..State::default()
        })
    };
    assert_eq!(
        fill_color(&scene_with(&column([disabled()]), &hover, &theme), "go"),
        theme.color["surface_variant"]
    );
    let mut bare = theme;
    bare.color.remove("accent-hover");
    bare.color.remove("accent-disabled");
    assert_eq!(
        fill_color(&scene_with(&column([interactive("go")]), &hover, &bare), "go"),
        bare.color["accent"]
    );
    assert_eq!(
        fill_color(&scene_with(&column([disabled()]), &hover, &bare), "go"),
        bare.color["accent"]
    );
}

#[test]
fn a_selected_node_takes_the_selected_variant_under_its_hover_and_disabled_ones() {
    let mut theme = Theme::dark();
    let [selected, selected_hover, selected_off] =
        ["#00ff00", "#00aa00", "#005500"].map(|hex| Color::parse(hex).unwrap());
    theme.color.insert("surface-selected".into(), selected);
    theme.color.insert("surface-selected-hover".into(), selected_hover);
    theme.color.insert("surface-selected-disabled".into(), selected_off);
    let row = |key: &str, state: State| {
        let mut node = interactive(key).state(state);
        node.style.fill = Some(Token::new("color.surface"));
        node.with_children([Node::container(format!("{key}-cell"))
            .layout(with(|s| s.size = px(10.0, 10.0)))
            .style(Style {
                fill: Some(Token::new("color.surface")),
                ..Style::default()
            })])
    };
    let on = State {
        selected: true,
        ..State::default()
    };
    let off = State {
        disabled: true,
        ..on.clone()
    };
    let tree = column([row("plain", State::default()), row("picked", on), row("off", off)]);
    let at_rest = scene_with(&tree, &zelazo_ir::Interaction::default(), &theme);
    assert_eq!(fill_color(&at_rest, "plain"), theme.color["surface"]);
    assert_eq!(fill_color(&at_rest, "picked"), selected);
    assert_eq!(
        fill_color(&at_rest, "picked-cell"),
        selected,
        "inside a selected node too"
    );
    assert_eq!(fill_color(&at_rest, "off"), selected_off);
    let hovered = zelazo_ir::Interaction {
        hover: Some(NodeKey::new("picked")),
        ..zelazo_ir::Interaction::default()
    };
    assert_eq!(
        fill_color(&scene_with(&tree, &hovered, &theme), "picked"),
        selected_hover
    );
}

#[test]
fn the_parts_of_a_text_take_the_colors_of_a_selected_row() {
    let mut theme = Theme::dark();
    let selected = Color::parse("#00ff00").unwrap();
    theme.color.insert("danger-selected".into(), selected);
    let row = |key: &str, state: State| {
        let mut words = Node::text(format!("{key}-words"), "3 failed");
        let part = TextSpan::new(0..1).color("color.danger");
        words.style.effects.text_spans = vec![TextSpan {
            fill: part.color.clone(),
            ..part
        }];
        card(key, 100.0, 30.0).state(state).with_children([words])
    };
    let on = State {
        selected: true,
        ..State::default()
    };
    let tree = column([row("plain", State::default()), row("picked", on)]);
    let scene = scene_with(&tree, &zelazo_ir::Interaction::default(), &theme);
    for (key, wanted) in [("plain", theme.color["danger"]), ("picked", selected)] {
        let words = NodeKey::new(format!("{key}-words"));
        let parts = scene.list.commands.iter().find_map(|command| match &command.op {
            Op::Text { spans, .. } if command.key == words => Some((spans[0].color, spans[0].fill)),
            _ => None,
        });
        assert_eq!(parts, Some((Some(wanted), Some(wanted))), "{key}");
    }
}

#[test]
fn a_link_in_a_selected_row_stays_readable_under_the_pointer() {
    let mut theme = Theme::dark();
    let link = |theme: &Theme, token: &str| {
        let mut words = Node::text("words", "a link");
        words.style.effects.text_spans = vec![TextSpan::new(0..6).color(token)];
        let on = State {
            selected: true,
            ..State::default()
        };
        let row = card("row", 100.0, 30.0).state(on).with_children([words]);
        let scene = scene_with(&row, &zelazo_ir::Interaction::default(), theme);
        scene.list.commands.iter().find_map(|command| match &command.op {
            Op::Text { spans, .. } => spans[0].color,
            _ => None,
        })
    };
    let at_rest = theme.color["accent_text-selected"];
    for token in [
        "color.accent_text",
        "color.accent_text-hover",
        "color.accent_text-pressed",
    ] {
        assert_eq!(link(&theme, token), Some(at_rest), "{token}");
    }
    let lit = Color::parse("#00ff00").unwrap();
    theme.color.insert("accent_text-selected-hover".into(), lit);
    assert_eq!(link(&theme, "color.accent_text-hover"), Some(lit));
    assert_eq!(link(&theme, "color.accent_text-pressed"), Some(at_rest));
}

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

#[test]
fn a_field_changes_its_border_under_the_pointer_and_its_fill_too_when_it_is_lit_whole() {
    let mut theme = Theme::dark();
    let (rest, over) = (Color::rgb(10, 20, 30), Color::rgb(40, 50, 60));
    theme.color.insert("combo".into(), rest);
    theme.color.insert("combo-pressed".into(), over);
    let fill = |style: Style| {
        let mut combo = interactive("combo");
        combo.role = Role::ComboBox;
        combo.style = style;
        combo.style.fill = Some(Token::new("color.combo"));
        let root = column([combo]);
        let pressed = zelazo_ir::Interaction {
            pressed: Some("combo".into()),
            ..Default::default()
        };
        let scene = zelazo_scene::build_scene_with(&root, &laid_out(&root), &theme, &pressed);
        let found = scene.list.commands.iter().find_map(|command| match command.op {
            Op::Fill { color, .. } if command.key.as_str() == "combo" => Some(color),
            _ => None,
        });
        found.unwrap()
    };
    assert_eq!(fill(Style::default()), rest);
    assert_eq!(fill(Style::default().lit_whole()), over);
}
