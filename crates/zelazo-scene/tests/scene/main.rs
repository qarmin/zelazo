use zelazo_ir::{
    Code, Dimension, Edges, Effects, FlexDirection, Layer, LayoutStyle, Node, Overflow, Position, Primitive, Role,
    Size, Style, Token,
};
use zelazo_layout::{EstimateMeasure, Layout, Rect, layout_window};
use zelazo_scene::{Op, Part, SpanPaint, build_scene};
use zelazo_theme::{Color, Theme};

mod changes;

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

fn scene(root: &Node) -> zelazo_scene::Scene {
    build_scene(root, &laid_out(root), &Theme::dark())
}

fn column(children: impl IntoIterator<Item = Node>) -> Node {
    Node::container("root")
        .layout(with(|s| s.direction = FlexDirection::Column))
        .with_children(children)
}

#[test]
fn a_styled_card_paints_shadow_fill_and_border_in_that_order() {
    let built = scene(&column([card("card", 100.0, 50.0)]));
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let parts: Vec<(&str, Part)> = built.list.commands.iter().map(|c| (c.key.as_str(), c.part)).collect();
    assert_eq!(
        parts,
        [("card", Part::Shadow), ("card", Part::Fill), ("card", Part::Border)]
    );
    let Op::Fill { rect, radii, color } = built.list.commands[1].op else {
        panic!("not a fill")
    };
    assert_eq!(rect, Rect::new(0.0, 0.0, 100.0, 50.0));
    assert_eq!(radii, zelazo_scene::Radii::all(6.0));
    assert_eq!(color, Theme::dark().color["surface"]);
}

#[test]
fn a_picture_is_cut_to_its_own_round_corners_also_where_a_box_around_it_cuts_it() {
    let picture = |radius: &str| {
        Node::image("cover", "cover")
            .layout(with(|s| {
                s.size = px(80.0, 80.0);
                s.shrink = 0.0;
            }))
            .style(Style {
                radius: Some(Token::new(radius.to_owned())),
                ..Style::default()
            })
    };
    let clip_of = |root: &Node| {
        let built = scene(root);
        let command = built.list.commands.iter().find(|c| c.part == Part::Content).unwrap();
        (command.clip, command.clip_radii)
    };
    let whole = Rect::new(0.0, 0.0, 80.0, 80.0);
    assert_eq!(
        clip_of(&column([picture("radius.md")])),
        (Some(whole), zelazo_scene::Radii::all(6.0))
    );
    assert_eq!(
        clip_of(&column([picture("radius.full")])).1,
        zelazo_scene::Radii::all(40.0)
    );
    let cut = Node::container("box")
        .layout(with(|s| {
            s.size = px(80.0, 50.0);
            s.overflow_x = Overflow::Clip;
            s.overflow_y = Overflow::Clip;
            s.shrink = 0.0;
        }))
        .child(picture("radius.md"));
    assert_eq!(
        clip_of(&column([cut])),
        (
            Some(Rect::new(0.0, 0.0, 80.0, 50.0)),
            zelazo_scene::Radii::new([6.0, 6.0, 0.0, 0.0])
        )
    );
}

#[test]
fn each_corner_takes_its_own_radius_and_the_shadow_and_border_follow_it() {
    let menu_item = card("item", 100.0, 50.0);
    let style = menu_item
        .style
        .clone()
        .corners(zelazo_ir::Corners::radii("radius.md", "radius.md", "2", "2"));
    let built = scene(&column([menu_item.style(style)]));
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let top_md_bottom_two = zelazo_scene::Radii::new([6.0, 6.0, 2.0, 2.0]);
    for command in &built.list.commands {
        let radii = match command.op {
            Op::Shadow { radii, .. } | Op::Fill { radii, .. } | Op::Stroke { radii, .. } => radii,
            ref other => panic!("{other:?}"),
        };
        assert_eq!(radii, top_md_bottom_two, "{:?}", command.part);
    }

    let unknown = card("item", 100.0, 50.0);
    let style = unknown.style.clone().corners(zelazo_ir::Corners {
        top_left: zelazo_ir::Corner::Token(Token::new("radius.huge")),
        ..zelazo_ir::Corners::NONE
    });
    let built = scene(&column([unknown.style(style)]));
    assert_eq!(built.diagnostics.len(), 1, "{:?}", built.diagnostics);
}

#[test]
fn text_without_a_style_uses_the_default_foreground_and_body_typography() {
    let built = scene(&column([Node::text("hello", "Hello")]));
    let Op::Text {
        text,
        typography,
        color,
        rect,
        ..
    } = &built.list.commands[0].op
    else {
        panic!("not text")
    };
    assert_eq!(text, "Hello");
    assert_eq!(*color, Theme::dark().color["on_surface"]);
    assert_eq!(typography, &Theme::dark().typography["body"]);
    assert_eq!(rect.height, 16.0);
    assert_eq!(built.list.commands[0].part, Part::Content);
}

#[test]
fn padded_text_is_drawn_inside_its_padding() {
    let padded = Node::text("hello", "Hello").layout(with(|s| s.padding = Edges::symmetric(3.0, 10.0)));
    let root = column([padded]);
    let layout = laid_out(&root);
    let node = layout.get(&"hello".into()).expect("laid out").rect;
    let built = build_scene(&root, &layout, &Theme::dark());
    let Op::Text { rect, .. } = &built.list.commands[0].op else {
        panic!("not text")
    };
    assert_eq!(
        *rect,
        Rect::new(node.x + 10.0, node.y + 3.0, node.width - 20.0, node.height - 6.0)
    );
}

#[test]
fn a_shifted_text_is_drawn_lower_while_its_box_stays() {
    let shifted = Node::text("hello", "Hello").style(Style::default().text_shift(1.0));
    let root = column([shifted]);
    let layout = laid_out(&root);
    let node = layout.get(&"hello".into()).expect("laid out").rect;
    let built = build_scene(&root, &layout, &Theme::dark());
    let Op::Text { rect, .. } = &built.list.commands[0].op else {
        panic!("not text")
    };
    assert_eq!(*rect, Rect::new(node.x, node.y + 1.0, node.width, node.height));
}

#[test]
fn colored_parts_of_a_text_resolve_their_tokens_and_fade_with_the_text() {
    let spanned = |opacity: Option<u8>| {
        let mut node = Node::text("hello", "Hello").style(
            Style::default()
                .text_color(1..3, "color.accent")
                .text_color(4..4, "color.danger")
                .text_color(3..5, "color.nope"),
        );
        node.style.effects.opacity = opacity;
        scene(&column([node]))
    };
    let built = spanned(None);
    let Op::Text { spans, color, .. } = &built.list.commands[0].op else {
        panic!("not text")
    };
    let accent = Theme::dark().color["accent"];
    assert_eq!(
        spans,
        &[SpanPaint {
            start: 1,
            end: 3,
            color: Some(accent),
            ..SpanPaint::default()
        }],
        "an empty span is dropped, an unknown token reported"
    );
    assert_eq!(built.diagnostics.len(), 1, "{:?}", built.diagnostics);
    assert_eq!(zelazo_scene::glyph_color(*color, spans, 2), accent);
    assert_eq!(zelazo_scene::glyph_color(*color, spans, 3), *color);
    let faded = spanned(Some(50));
    let Op::Text { spans, .. } = &faded.list.commands[0].op else {
        panic!("not text")
    };
    assert_eq!(spans[0].color.map(|color| color.a), Some(128));
}

#[test]
fn media_nodes_become_media_commands() {
    let mut image = Node::new("logo", Role::Image).layout(with(|s| s.size = px(20.0, 20.0)));
    image.kind = Primitive::Image("logo.png".into());
    let mut video = Node::new("cam", Role::Video).layout(with(|s| s.size = px(40.0, 30.0)));
    video.kind = Primitive::Video("camera-1".into());
    let stats = scene(&column([image, video])).list.stats();
    assert_eq!((stats.images, stats.videos, stats.commands), (1, 1, 2));
}

#[test]
fn hidden_and_fully_clipped_nodes_produce_no_commands() {
    let hidden = card("hidden", 50.0, 50.0).layout(with(|s| s.display = zelazo_ir::Display::Hidden));
    let clipper = Node::container("clipper").layout(with(|s| {
        s.size = px(10.0, 10.0);
        s.overflow_x = Overflow::Clip;
        s.overflow_y = Overflow::Clip;
        s.shrink = 0.0;
    }));
    let outside = card("outside", 20.0, 20.0).layout(with(|s| {
        s.position = Position::Absolute;
        s.inset = Edges {
            left: Some(50.0),
            top: Some(50.0),
            ..Edges::default()
        };
        s.size = px(20.0, 20.0);
    }));
    let built = scene(&column([hidden, clipper.child(outside)]));
    assert!(built.list.commands.is_empty(), "{:?}", built.list.commands);
}

#[test]
fn every_command_carries_the_clip_of_its_node_and_popups_do_not() {
    let clipper = Node::container("clipper").layout(with(|s| {
        s.size = px(100.0, 100.0);
        s.overflow_x = Overflow::Clip;
        s.overflow_y = Overflow::Clip;
        s.shrink = 0.0;
    }));
    let popup = card("popup", 150.0, 20.0).layer(Layer::Popup).layout(with(|s| {
        s.size = px(150.0, 20.0);
        s.position = Position::Absolute;
        s.inset = Edges {
            left: Some(0.0),
            top: Some(0.0),
            ..Edges::default()
        };
    }));
    let inside = card("inside", 200.0, 20.0);
    let built = scene(&column([clipper.with_children([inside, popup])]));
    let clip_of = |key: &str| {
        built
            .list
            .commands
            .iter()
            .find(|c| c.key.as_str() == key)
            .map(|c| c.clip)
    };
    assert_eq!(clip_of("inside"), Some(Some(Rect::new(0.0, 0.0, 100.0, 100.0))));
    assert_eq!(clip_of("popup"), Some(None));
    let order: Vec<&str> = built.list.commands.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(order.last(), Some(&"popup"), "popups paint last");
}

#[test]
fn bad_tokens_and_foreign_layouts_are_diagnostics() {
    let broken = Node::container("root").child(Node::container("box").layout(with(|s| s.size = px(10.0, 10.0))).style(
        Style {
            fill: Some(Token::new("color.sufrace")),
            radius: Some(Token::new("space.md")),
            ..Style::default()
        },
    ));
    let built = scene(&broken);
    let codes: Vec<Code> = built.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::UnknownToken, Code::WrongTokenCategory]);
    assert_eq!(
        built
            .diagnostics
            .iter()
            .next()
            .unwrap()
            .node
            .as_ref()
            .unwrap()
            .to_string(),
        "root/box"
    );

    let other = column([card("other", 10.0, 10.0)]);
    let mismatch = build_scene(&broken, &laid_out(&other), &Theme::dark());
    assert!(mismatch.diagnostics.has(Code::LayoutMismatch) && mismatch.list.commands.is_empty());
}

#[test]
fn nodes_sharing_a_style_paint_alike_and_each_reports_its_bad_token() {
    let bad = |key: &str| {
        Node::container(key)
            .layout(with(|s| s.size = px(10.0, 10.0)))
            .style(Style {
                fill: Some(Token::new("color.sufrace")),
                ..Style::default()
            })
    };
    let built = scene(&column([
        card("a", 10.0, 10.0),
        bad("x"),
        card("b", 10.0, 10.0),
        bad("y"),
    ]));
    let theme = Theme::dark();
    let surface = theme.color(&Token::new("color.surface")).unwrap();
    let fills: Vec<(&str, Color)> = built
        .list
        .commands
        .iter()
        .filter_map(|c| match c.op {
            Op::Fill { color, .. } => Some((c.key.as_str(), color)),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [("a", surface), ("b", surface)]);
    let nodes: Vec<String> = built
        .diagnostics
        .iter()
        .filter(|d| d.code == Code::UnknownToken)
        .filter_map(|d| d.node.as_ref().map(ToString::to_string))
        .collect();
    assert_eq!(nodes, ["root/x", "root/y"]);
}

#[test]
fn stats_count_commands_by_kind() {
    let stats = scene(&column([card("a", 10.0, 10.0), Node::text("t", "x")]))
        .list
        .stats();
    assert_eq!(
        (stats.commands, stats.shadows, stats.fills, stats.strokes, stats.texts),
        (4, 1, 1, 1, 1)
    );
}

#[test]
fn intersecting_returns_the_commands_a_partial_repaint_needs_in_paint_order() {
    let built = scene(&column([card("a", 100.0, 50.0), card("b", 100.0, 50.0)]));
    let keys = |region: Rect| {
        built
            .list
            .intersecting(region)
            .map(|c| (c.key.to_string(), c.part))
            .collect::<Vec<_>>()
    };
    assert!(
        keys(Rect::new(10.0, 10.0, 5.0, 5.0))
            .iter()
            .all(|(key, _)| key == "a" || key == "b")
    );
    assert!(keys(Rect::new(10.0, 120.0, 5.0, 5.0)).is_empty());
    assert!(keys(Rect::new(10.0, 60.0, 5.0, 5.0)).iter().all(|(key, _)| key == "b"));
}
