use std::path::PathBuf;

use zelazo_ir::{Dimension, Edges, Effects, FlexDirection, LayoutStyle, Node, Position, Role, Size, Style};
use zelazo_layout::layout_window;
use zelazo_raster_cpu::{CpuRenderer, Frame, compare};
use zelazo_scene::{Damage, DisplayList, NoAssets, build_scene, diff};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::{Color, Theme};

const BACKGROUND: Color = Color::rgb(20, 22, 26);

fn card(key: &str, width: f32, height: f32) -> Node {
    Node::container(key)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some("color.surface".into()),
            border: Some("color.border".into()),
            radius: Some("radius.md".into()),
            effects: Effects {
                elevation: Some("elevation.high".into()),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        })
}

fn at(key: &str, x: f32, y: f32) -> Node {
    card(key, 60.0, 40.0).layout(LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(x),
            top: Some(y),
            ..Edges::default()
        },
        size: Size {
            width: Dimension::Px(60.0),
            height: Dimension::Px(40.0),
        },
        ..LayoutStyle::default()
    })
}

fn scene_of(root: &Node, text: &SharedText, width: f32, height: f32) -> DisplayList {
    let theme = Theme::dark();
    let measure = TextMeasure::new(text.clone(), theme.clone());
    let layout = layout_window(root, Size { width, height }, &measure);
    let built = build_scene(root, &layout, &theme);
    assert!(
        layout.diagnostics.is_empty() && built.diagnostics.is_empty(),
        "{:?} {:?}",
        layout.diagnostics,
        built.diagnostics
    );
    built.list
}

fn window(children: impl IntoIterator<Item = Node>) -> Node {
    Node::container("root").with_children(children)
}

fn repaint_equals_full_render(before: &Node, after: &Node) -> Option<zelazo_raster_cpu::RenderStats> {
    let text = SharedText::new();
    let (old_list, new_list) = (
        scene_of(before, &text, 240.0, 160.0),
        scene_of(after, &text, 240.0, 160.0),
    );
    let mut renderer = CpuRenderer::new(text);
    let mut frame = renderer
        .render(&old_list, 240, 160, BACKGROUND, &NoAssets)
        .expect("valid")
        .frame;
    let damage = diff(&old_list, &new_list).damage;
    let expected = renderer
        .render(&new_list, 240, 160, BACKGROUND, &NoAssets)
        .expect("valid");
    let mut stats = None;
    match damage {
        Damage::None => {}
        Damage::Regions(regions) => {
            stats = Some(
                renderer
                    .repaint(&mut frame, &new_list, &regions, BACKGROUND, &NoAssets)
                    .1,
            );
        }
        Damage::Full => frame = expected.frame.clone(),
    }
    let result = compare(&frame, &expected.frame, 0).expect("same size");
    assert!(
        result.is_identical(),
        "partial repaint differs from the full render in {} pixels at {:?}",
        result.differing,
        result.bounds
    );
    stats
}

#[test]
fn repainting_the_damage_equals_rendering_everything_again() {
    let label = |text: &str| {
        Node::text("label", text).layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                left: Some(100.0),
                top: Some(100.0),
                ..Edges::default()
            },
            ..LayoutStyle::default()
        })
    };
    let text_only = repaint_equals_full_render(
        &window([at("a", 10.0, 10.0), at("b", 40.0, 30.0), label("old")]),
        &window([at("a", 10.0, 10.0), at("b", 40.0, 30.0), label("brand new text")]),
    );
    let stats = text_only.expect("a text change is a partial repaint");
    assert!(
        stats.skipped > 0 && stats.drawn < stats.commands,
        "the cards far from the text are not redrawn: {stats:?}"
    );
    repaint_equals_full_render(
        &window([at("a", 10.0, 10.0), at("b", 40.0, 30.0)]),
        &window([at("a", 12.0, 14.0), at("b", 40.0, 30.0)]),
    );
    repaint_equals_full_render(
        &window([at("a", 10.0, 10.0), at("b", 40.0, 30.0)]),
        &window([at("a", 10.0, 10.0)]),
    );
    repaint_equals_full_render(
        &window([at("a", 10.0, 10.0)]),
        &window([at("a", 10.0, 10.0), at("c", 150.0, 100.0)]),
    );
}

#[test]
fn two_renderers_produce_the_same_pixels() {
    let text = SharedText::new();
    let list = scene_of(
        &window([at("a", 10.0, 10.0), Node::text("t", "same")]),
        &text,
        240.0,
        160.0,
    );
    let render = |text: SharedText| {
        CpuRenderer::new(text)
            .render(&list, 240, 160, BACKGROUND, &NoAssets)
            .expect("valid")
            .frame
    };
    assert_eq!(render(text), render(SharedText::new()));
}

fn settings_form() -> Node {
    let column = LayoutStyle {
        direction: FlexDirection::Column,
        gap: 8.0,
        padding: Edges::all(16.0),
        ..LayoutStyle::default()
    };
    let panel = Style {
        fill: Some("color.surface".into()),
        border: Some("color.border".into()),
        radius: Some("radius.md".into()),
        effects: Effects {
            elevation: Some("elevation.low".into()),
            ..Effects::default()
        }
        .into(),
        ..Style::default()
    };
    let button = Style {
        fill: Some("color.accent".into()),
        foreground: Some("color.on_accent".into()),
        radius: Some("radius.sm".into()),
        ..Style::default()
    };
    let heading = Style {
        typography: Some("type.heading".into()),
        ..Style::default()
    };
    let muted = Style {
        foreground: Some("color.on_surface_muted".into()),
        typography: Some("type.caption".into()),
        ..Style::default()
    };
    let inner = LayoutStyle {
        size: Size {
            width: Dimension::Px(320.0),
            height: Dimension::Auto,
        },
        padding: Edges::all(12.0),
        gap: 8.0,
        direction: FlexDirection::Column,
        ..LayoutStyle::default()
    };
    let button_layout = LayoutStyle {
        padding: Edges::symmetric(6.0, 12.0),
        align_self: Some(zelazo_ir::Align::Start),
        ..LayoutStyle::default()
    };
    Node::container("root")
        .layout(column)
        .style(Style {
            fill: Some("color.background".into()),
            ..Style::default()
        })
        .child(
            Node::container("panel").layout(inner).style(panel).with_children([
                Node::text("title", "Ustawienia").role(Role::Heading).style(heading),
                Node::text("hint", "Zmiany działają od razu: zażółć gęślą jaźń").style(muted),
                Node::new("save", Role::Button)
                    .layout(button_layout)
                    .style(button)
                    .child(Node::text("save_label", "Zapisz")),
            ]),
        )
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/settings_form.png")
}

#[test]
fn the_settings_form_matches_the_stored_screenshot_pixel_for_pixel() {
    let text = SharedText::new();
    let list = scene_of(&settings_form(), &text, 400.0, 240.0);
    let theme = Theme::dark();
    let background = *theme.color.get("background").expect("background color");
    let frame = CpuRenderer::new(text)
        .render(&list, 400, 240, background, &NoAssets)
        .expect("valid")
        .frame;
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        frame.save_png(&golden_path()).expect("writable");
    }
    let stored = Frame::from_png(&std::fs::read(golden_path()).expect("stored screenshot")).expect("a PNG");
    let result = compare(&frame, &stored, 0).expect("same size");
    assert!(
        result.is_identical(),
        "{} pixels differ at {:?}; run with UPDATE_GOLDEN=1 only for a deliberate visual change",
        result.differing,
        result.bounds
    );
}
