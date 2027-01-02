use super::*;
use crate::{CheckState, Cursor, EventKind, Extent, ImageSource, Layer, Limits, Node, Polyline, Role, TextPlacement};

/// One node per field of a node, each differing from `base` in that field alone.
fn variants(base: &Node) -> Vec<Node> {
    let with = |change: &dyn Fn(&mut Node)| {
        let mut node = base.clone();
        change(&mut node);
        node
    };
    vec![
        with(&|node| node.key = "other".into()),
        with(&|node| node.role = Role::Checkbox),
        with(&|node| node.kind = Primitive::Text("text!".into())),
        with(&|node| node.kind = Primitive::Image("text".into())),
        with(&|node| node.kind = Primitive::Image(ImageSource::mask("text"))),
        with(&|node| node.kind = Primitive::Video("text".to_owned())),
        with(&|node| node.kind = Primitive::Canvas("text".to_owned())),
        with(&|node| node.kind = Primitive::Container),
        with(&|node| node.name = Some("name".into())),
        with(&|node| node.name = Some(TextContent::Message("name".to_owned()))),
        with(&|node| node.description = Some(Box::new("name".into()))),
        with(&|node| node.state.disabled = true),
        with(&|node| node.state.checked = Some(CheckState::Off)),
        with(&|node| node.state.checked = Some(CheckState::Mixed)),
        with(&|node| node.state.selected = true),
        with(&|node| node.state.expanded = Some(false)),
        with(&|node| node.state.invalid = true),
        with(&|node| node.state.busy = true),
        with(&|node| node.state.read_only = true),
        with(&|node| node.access_key = Some('n')),
        with(&|node| node.max_chars = std::num::NonZeroU32::new(5)),
        with(&|node| node.state.value = Some(Value::Number(0.0))),
        with(&|node| node.state.value = Some(Value::Text(String::new()))),
        with(&|node| node.state.current = true),
        with(&|node| node.state.extent = Some(Box::new(Extent::Number(Limits::default())))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Number(Limits::new(0.0, f64::INFINITY, 0.0))))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Number(Limits::new(f64::NEG_INFINITY, 0.0, 0.0))))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Items { count: 3, many: false }))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Items { count: 3, many: true }))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Item(3)))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Level(3)))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Branch { at: 3, level: 0 }))),
        with(&|node| node.state.extent = Some(Box::new(Extent::Branch { at: 0, level: 3 }))),
        with(&|node| node.listens = [EventKind::Press].into_iter().collect()),
        with(&|node| node.layer = Layer::Popup),
        with(&|node| node.cursor = Some(Cursor::Arrow)),
        with(&|node| node.cursor = Some(Cursor::Text)),
        with(&|node| {
            node.ties = Some(Box::new(crate::Ties {
                forward_focus: Some("n".into()),
                ..crate::Ties::default()
            }));
        }),
        with(&|node| {
            node.ties = Some(Box::new(crate::Ties {
                owner: Some("n".into()),
                ..crate::Ties::default()
            }));
        }),
        with(&|node| {
            node.ties = Some(Box::new(crate::Ties {
                scrolls_with: Some("n".into()),
                ..crate::Ties::default()
            }));
        }),
        with(&|node| node.focusing = crate::Focusing::ByPress),
        with(&|node| node.focusing = crate::Focusing::Kept),
        with(&|node| node.focusing = crate::Focusing::ByTyping),
        with(&|node| node.focusing = crate::Focusing::ByEnter),
        with(&|node| node.hold_ms = std::num::NonZeroU16::new(800)),
        with(&|node| node.view_margin = 200),
        with(&|node| node.covered_above = 200),
        with(&|node| node.placement = crate::Placement::KeptInWindow),
        with(&|node| node.placement = crate::Placement::Anchored(crate::Anchor::default())),
        with(&|node| node.placement = crate::Placement::Anchored(crate::Anchor::default().fit())),
        with(&|node| node.placement = crate::Placement::Anchored(crate::Anchor::default().bridge())),
        with(&|node| node.marks.insert(crate::NodeMark::Overhangs)),
        with(&|node| node.input_mode = crate::InputMode::Digits),
        with(&|node| node.capitalize = crate::Capitalize::Sentences),
        with(&|node| node.pan = crate::Pan::Scroll),
        with(&|node| node.pan = crate::Pan::Grip),
        with(&|node| node.pan = crate::Pan::Yields),
        with(&|node| node.pan = crate::Pan::Along(crate::PanAxis::Horizontal)),
        with(&|node| node.pan = crate::Pan::Along(crate::PanAxis::Vertical)),
        with(&|node| node.reveal_focus = crate::RevealFocus::Off),
        with(&|node| node.reveal_focus = crate::RevealFocus::Nearest),
        with(&|node| node.reveal_focus = crate::RevealFocus::NearestWithRoom),
        with(&|node| node.reveal_focus = crate::RevealFocus::End),
        with(&|node| node.pan = crate::Pan::ScrollRows(1.0)),
        with(&|node| node.pan = crate::Pan::ScrollPages(1.0)),
        with(&|node| node.pan = crate::Pan::ElasticScroll { rows: None }),
        with(&|node| node.pan = crate::Pan::ElasticScroll { rows: Some(1.0) }),
        with(&|node| {
            node.pan = crate::Pan::Value(Box::new(crate::PanValue {
                value: 1.0,
                min: 0.0,
                max: 2.0,
                axis: crate::PanAxis::Vertical,
                unit: -1.0,
                whole: true,
                elastic: false,
                max_speed: None,
            }));
        }),
        with(&|node| {
            node.pan = crate::Pan::Value(Box::new(crate::PanValue {
                value: 1.0,
                min: 0.0,
                max: 2.0,
                axis: crate::PanAxis::Vertical,
                unit: -1.0,
                whole: true,
                elastic: true,
                max_speed: None,
            }));
        }),
        with(&|node| {
            node.pan = crate::Pan::Value(Box::new(crate::PanValue {
                value: 1.0,
                min: 0.0,
                max: 2.0,
                axis: crate::PanAxis::Vertical,
                unit: -1.0,
                whole: true,
                elastic: false,
                max_speed: Some(2500.0),
            }));
        }),
        with(&|node| node.layout.display = crate::Display::Block),
        with(&|node| node.layout.direction = crate::FlexDirection::Column),
        with(&|node| node.layout.wrap = true),
        with(&|node| node.layout.gap = 1.0),
        with(&|node| node.layout.padding.left = 1.0),
        with(&|node| node.layout.padding.top = 1.0),
        with(&|node| node.layout.margin.right = 1.0),
        with(&|node| node.layout.margin.bottom = 1.0),
        with(&|node| node.layout.size.width = Dimension::Px(1.0)),
        with(&|node| node.layout.size.height = Dimension::Percent(1.0)),
        with(&|node| node.layout.min_size.width = Dimension::Px(1.0)),
        with(&|node| node.layout.max_size.height = Dimension::Px(1.0)),
        with(&|node| node.layout.grow = 1.0),
        with(&|node| node.layout.shrink = 0.0),
        with(&|node| node.layout.basis = Dimension::Px(0.0)),
        with(&|node| node.layout.align_items = crate::Align::Center),
        with(&|node| node.layout.align_self = Some(crate::Align::Stretch)),
        with(&|node| node.layout.justify = crate::Justify::End),
        with(&|node| node.layout.position = crate::Position::Absolute),
        with(&|node| node.layout.position = crate::Position::Fixed),
        with(&|node| node.layout.inset.top = Some(0.0)),
        with(&|node| node.layout.inset.left = Some(0.0)),
        with(&|node| node.layout.overflow_x = crate::Overflow::Clip),
        with(&|node| node.layout.overflow_y = crate::Overflow::Scroll),
        with(&|node| node.layout.aspect_ratio = Some(1.0)),
        with(&|node| node.layout.aspect_ratio = Some(2.0)),
        with(&|node| node.layout.grid.scrolled_height = Some(0.0)),
        with(&|node| node.layout.grid.scrolled_height = Some(6e9)),
        with(&|node| node.layout.grid.columns = vec![Track::Auto]),
        with(&|node| node.layout.grid.columns = vec![Track::Fr(1.0)]),
        with(&|node| node.layout.grid.rows = vec![Track::Auto]),
        with(&|node| node.layout.grid.auto_rows = vec![Track::Auto]),
        with(&|node| node.layout.grid.column = crate::GridPlace::at(1)),
        with(&|node| node.layout.grid.row = crate::GridPlace::at(1)),
        with(&|node| node.layout.grid.row = crate::GridPlace::spanning(1, 2)),
        with(&|node| node.style.fill = Some("a".into())),
        with(&|node| node.style.foreground = Some("a".into())),
        with(&|node| node.style.border = Some("a".into())),
        with(&|node| node.style.radius = Some("a".into())),
        with(&|node| node.style.typography = Some("a".into())),
        with(&|node| node.style.effects.variant = Some("a".into())),
        with(&|node| node.style.effects.elevation = Some("a".into())),
        with(&|node| node.style.effects.motion = Some("a".into())),
        with(&|node| node.style.effects.opacity = Some(0)),
        with(&|node| node.style.effects.opacity = Some(1)),
        with(&|node| node.style.effects.border_width = Some(crate::Px(1.0))),
        with(&|node| node.style.effects.border_width = Some(crate::Px(2.0))),
        with(&|node| node.style.effects.corners = Some(crate::Corners::ALL)),
        with(&|node| node.style.effects.fit = Some(MediaFit::Cover)),
        with(&|node| node.style.effects.focus_ring = Some(FocusRing::Hidden)),
        with(&|node| node.style.effects.shown = Some(Shown::Hovered)),
        with(&|node| node.style.effects.shown = Some(Shown::Pressed)),
        with(&|node| node.style.effects.shown = Some(Shown::Focused)),
        with(&|node| node.style.effects.part = true),
        with(&|node| node.style.effects.corners = Some(crate::Corners::LEFT)),
        with(&|node| node.style.effects.corners = Some(crate::Corners::radii("a", "a", "b", "b"))),
        with(&|node| node.style.effects.corners = Some(crate::Corners::radii("a", "a", "c", "b"))),
        with(&|node| node.style.effects.text = Some(TextPlacement::default())),
        with(&|node| node.style.effects.text = Some(TextPlacement::CENTER)),
        with(&|node| node.style.effects.text_shift = Some(crate::style::Px(1.0))),
        with(&|node| node.style = node.style.clone().text_color(0..1, "color.a")),
        with(&|node| node.style = node.style.clone().text_color(0..2, "color.a")),
        with(&|node| node.style = node.style.clone().text_color(0..1, "color.b")),
        with(&|node| node.style = node.style.clone().text_overflow(crate::TextOverflow::Clip)),
        with(&|node| node.style = node.style.clone().text_overflow(crate::TextOverflow::Ellipsis)),
        with(&|node| {
            let two = std::num::NonZeroU8::new(2).unwrap();
            node.style = node
                .style
                .clone()
                .text_overflow(crate::TextOverflow::EllipsisAfter(two));
        }),
        with(&|node| {
            let three = std::num::NonZeroU8::new(3).unwrap();
            node.style = node
                .style
                .clone()
                .text_overflow(crate::TextOverflow::EllipsisAfter(three));
        }),
        with(&|node| node.style = node.style.clone().text_vertical(crate::TextAlign::End)),
        with(&|node| node.style = node.style.clone().text_decoration(crate::TextDecoration::UNDERLINE)),
        with(&|node| node.style = node.style.clone().text_decoration(crate::TextDecoration::LINE_THROUGH)),
        with(&|node| {
            node.style = node
                .style
                .clone()
                .text_decoration(crate::TextDecoration::under_character(0));
        }),
        with(&|node| {
            node.style = node
                .style
                .clone()
                .text_decoration(crate::TextDecoration::under_character(1));
        }),
        with(&|node| node.style = node.style.clone().border_dash(3.0, 3.0)),
        with(&|node| node.style = node.style.clone().border_dash(3.0, 4.0)),
        with(&|node| node.style = node.style.clone().border_gap(3.0, 4.0)),
        with(&|node| node.style = node.style.clone().border_gap(3.0, 5.0)),
        with(&|node| node.style = node.style.clone().border_sides(crate::Side::Top, crate::Side::Top)),
        with(&|node| node.style = node.style.clone().border_sides(crate::Side::Top, crate::Side::Right)),
        with(&|node| node.style = node.style.clone().translate(0.0, 4.0)),
        with(&|node| node.style = node.style.clone().translate(4.0, 0.0)),
        with(&|node| node.style = node.style.clone().scale(1.5)),
        with(&|node| node.style = node.style.clone().enter_from(0.0, 4.0)),
        with(&|node| node.style = node.style.clone().enter_scale(1.5)),
        with(&|node| node.style = node.style.clone().pixelated()),
        with(&|node| node.style = node.style.clone().backdrop_blur(4.0)),
        with(&|node| node.style = node.style.clone().backdrop_blur(6.0)),
        with(&|node| node.style = node.style.clone().themed("dark")),
        with(&|node| node.style = node.style.clone().travels()),
        with(&|node| node.style = node.style.clone().glides()),
        with(&|node| node.style = node.style.clone().direction(crate::WritingDirection::Rtl)),
        with(&|node| node.style = node.style.clone().direction(crate::WritingDirection::Ltr)),
        with(&|node| node.style = node.style.clone().themed("light")),
    ]
}

#[test]
fn every_field_of_a_node_changes_its_digest_and_equal_nodes_have_equal_digests() {
    let base = Node::text("n", "text");
    assert_eq!(base.digest(), base.digest());
    let variants = variants(&base);
    let mut seen = vec![base.digest()];
    for variant in &variants {
        assert!(!base.same_content(variant), "{variant:?}");
        assert_eq!(variant.digest(), variant.clone().digest());
        assert!(!seen.contains(&variant.digest()), "{variant:?}");
        seen.push(variant.digest());
    }
}

#[test]
fn a_page_of_look_alike_nodes_and_every_bit_of_a_number_give_other_digests() {
    let mut seen = std::collections::HashSet::new();
    for index in 0..100_000 {
        let button = Node::new(format!("w-{index}"), Role::Button).named(format!("w {index}"));
        let label = Node::text(format!("w-{index}-label"), format!("w {index}"));
        assert!(seen.insert(button.digest()) && seen.insert(label.digest()), "{index}");
    }
    let base = Node::container("n");
    for bit in 0..32 {
        let mut node = base.clone();
        node.layout.gap = f32::from_bits(1 << bit);
        assert!(seen.insert(node.digest()), "gap bit {bit}");
        node.layout.gap = 0.0;
        node.layout.padding.left = f32::from_bits(1 << bit);
        assert!(seen.insert(node.digest()), "padding bit {bit}");
    }
    // The same words in another field or another order are another node.
    let mut first = base.clone();
    first.layout.grow = 2.0;
    first.layout.shrink = 3.0;
    let mut second = base;
    second.layout.grow = 3.0;
    second.layout.shrink = 2.0;
    assert_ne!(first.digest(), second.digest());
    assert_ne!(
        Node::text("ab", "c").digest(),
        Node::text("a", "bc").digest(),
        "texts in a row are not read as two others"
    );
}

#[test]
fn the_children_are_not_part_of_it() {
    let alone = Node::container("n");
    assert_eq!(alone.digest(), alone.child(Node::text("child", "x")).digest());
}

#[test]
fn a_negative_zero_is_another_number_though_it_compares_equal() {
    let mut negative = Node::text("n", "text");
    negative.layout.gap = -0.0;
    let zero = Node::text("n", "text");
    assert!(zero.same_content(&negative));
    assert_ne!(zero.digest(), negative.digest());
}

#[test]
fn shapes_and_long_content_are_told_apart() {
    let line = |points: Vec<[f32; 2]>, width: f32, closed: bool| Node {
        kind: Primitive::Polyline(Box::new(Polyline {
            points,
            width,
            closed,
            ..Polyline::default()
        })),
        ..Node::container("line")
    };
    let lines = [
        line(vec![[0.0, 0.0], [1.0, 1.0]], 1.0, false),
        line(vec![[0.0, 0.0], [1.0, 2.0]], 1.0, false),
        line(vec![[0.0, 0.0], [1.0, 1.0]], 2.0, false),
        line(vec![[0.0, 0.0], [1.0, 1.0]], 1.0, true),
        line(vec![[0.0, 0.0]], 1.0, false),
        Node {
            kind: Primitive::Polyline(Box::new(Polyline::new(vec![[0.0, 0.0], [1.0, 1.0]], 1.0).in_box())),
            ..Node::container("line")
        },
        line((0..300).map(|x| [x as f32, 0.0]).collect(), 1.0, false),
        line(
            (0..300).map(|x| [x as f32, if x == 299 { 1.0 } else { 0.0 }]).collect(),
            1.0,
            false,
        ),
    ];
    let shades = [
        Node::gradient("line", "a", "b", false),
        Node::gradient("line", "a", "b", true),
        Node::gradient("line", "b", "a", false),
        Node::gradient_through("line", vec!["a".into(), "c".into(), "b".into()], 0.0),
        Node::gradient_through("line", vec!["a".into(), "b".into()], 0.0),
        Node::gradient_through("line", vec!["a".into(), "b".into()], 45.0),
        Node::radial_gradient("line", vec!["a".into(), "b".into()]),
        Node::conic_gradient("line", vec!["a".into(), "b".into()], 0.0),
    ];
    let long = |tail: &str| Node::text("line", format!("{}{tail}", "x".repeat(2000)));
    let texts = [long("a"), long("b"), long("a").named("x"), long("a").named("y")];
    let mut seen = Vec::new();
    for node in lines.iter().chain(&shades).chain(&texts) {
        assert!(!seen.contains(&node.digest()), "{node:?}");
        seen.push(node.digest());
    }
}
