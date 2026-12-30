use zelazo_ir::NodeKey;
use zelazo_scene::{DisplayList, Part};
use zelazo_theme::{Shadow, Theme};

use super::*;
use crate::scene::atlas::Slot;

pub(super) const WINDOW: Rect = Rect {
    x: 0.0,
    y: 0.0,
    width: 200.0,
    height: 100.0,
};

fn command(clip: Option<Rect>, op: Op) -> Command {
    Command::new(NodeKey::new("node"), Part::Fill, clip, op)
}

/// Every glyph has a 6x10 bitmap; the sources "a" and "b" are textures 0 and 1, `full` says the atlas is.
pub(super) struct Fake {
    pub full: bool,
}

impl Resources for Fake {
    fn glyph(&mut self, key: GlyphKey, _: &FontFace, _: f32) -> Result<Glyph, AtlasFull> {
        if self.full {
            return Err(AtlasFull);
        }
        Ok(Glyph::InAtlas(Slot {
            x: key.glyph,
            y: key.step_x,
            width: 6,
            height: 10,
            left: 0,
            top: -10,
            colored: false,
        }))
    }

    fn triangles(&mut self, _: u64, points: &[[f32; 2]]) -> std::sync::Arc<[Triangle]> {
        crate::scene::triangles::triangulate(points).into()
    }

    fn media(&mut self, _: MediaKind, source: &str, _: zelazo_ir::Sampling, _: (f32, f32)) -> Option<u32> {
        ["a", "b"]
            .iter()
            .position(|&name| name == source)
            .map(|index| index as u32)
    }

    fn video_waiting(&self, source: &str) -> bool {
        source == "camera"
    }

    fn media_size(&self, _: MediaKind, _: &str, _: (f32, f32)) -> Option<(u32, u32)> {
        Some((8, 6))
    }
}

fn built_quads(commands: Vec<Command>) -> (Quads, BuildStats) {
    let mut quads = Quads::default();
    let stats = build(
        &DisplayList::from_iter(commands),
        WINDOW,
        &SharedText::new(),
        &mut Fake { full: false },
        &mut quads,
    )
    .unwrap();
    (quads, stats)
}

fn built(commands: Vec<Command>) -> (Vec<Instance>, BuildStats) {
    let (quads, stats) = built_quads(commands);
    (quads.instances, stats)
}

#[test]
fn media_with_pixels_is_a_textured_quad_and_media_without_the_placeholder() {
    let rect = Rect::new(10.5, 20.0, 30.0, 40.0);
    let image = |source: &str| {
        command(
            None,
            Op::Image {
                rect,
                source: source.to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        )
    };
    let video = command(
        None,
        Op::Video {
            rect,
            source: "b".to_owned(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: zelazo_theme::Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    );
    let (quads, stats) = built_quads(vec![image("nope"), image("a"), video]);
    assert_eq!(stats.missing_media, 1);
    assert_eq!(quads.textured, [(1, 0), (2, 1)]);
    let [placeholder, shown, _] = quads.instances[..] else {
        panic!("three quads")
    };
    assert_eq!(placeholder.params[2], KIND_FILL);
    assert_eq!(placeholder.color, premultiplied(PLACEHOLDER));
    assert_eq!(shown.params[2], KIND_MEDIA);
    assert_eq!(shown.color, [1.0; 4]);
    assert_eq!(shown.shape, [10.5, 20.0, 30.0, 40.0]);
    assert_eq!(shown.bounds, [10.0, 20.0, 31.0, 40.0]);
}

#[test]
fn a_fill_is_one_quad_with_premultiplied_color_and_its_clip() {
    let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
    let clip = Rect::new(0.0, 0.0, 25.0, 50.0);
    let (instances, stats) = built(vec![command(
        Some(clip),
        Op::Fill {
            rect,
            radii: zelazo_scene::Radii::all(4.0),
            color: Color::rgba(255, 0, 0, 51),
        },
    )]);
    assert_eq!(stats.drawn, 1);
    let instance = instances[0];
    assert_eq!(instance.bounds, [10.0, 20.0, 30.0, 40.0]);
    assert_eq!(instance.shape, instance.bounds);
    assert_eq!(instance.clip, [0.0, 0.0, 25.0, 50.0]);
    assert_eq!(instance.color, [0.2, 0.0, 0.0, 0.2]);
    assert_eq!(instance.params, [0.0, 0.0, KIND_FILL, 0.0]);
    assert_eq!(instance.radii, [4.0; 4]);
}

#[test]
fn a_box_between_pixels_is_drawn_on_every_pixel_it_touches() {
    let (instances, _) = built(vec![command(
        None,
        Op::Fill {
            rect: Rect::new(10.5, 10.25, 100.0, 60.0),
            radii: zelazo_scene::Radii::ZERO,
            color: Color::rgb(1, 2, 3),
        },
    )]);
    assert_eq!(instances[0].bounds, [10.0, 10.0, 101.0, 61.0]);
    assert_eq!(instances[0].shape, [10.5, 10.25, 100.0, 60.0]);
}

#[test]
fn commands_outside_the_window_or_their_clip_are_left_out() {
    let fill = |rect, clip| {
        command(
            clip,
            Op::Fill {
                rect,
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            },
        )
    };
    let (instances, stats) = built(vec![
        fill(Rect::new(500.0, 0.0, 10.0, 10.0), None),
        fill(Rect::new(0.0, 0.0, 10.0, 10.0), Some(Rect::new(50.0, 50.0, 5.0, 5.0))),
        fill(Rect::new(190.0, 90.0, 50.0, 50.0), None),
    ]);
    assert_eq!((instances.len(), stats.drawn, stats.skipped), (1, 1, 2));
    assert_eq!(instances[0].clip, UNCLIPPED);
}

#[test]
fn a_shadow_covers_its_reach_and_blurs_the_moved_and_spread_box() {
    let shadow = Shadow {
        x: 2.0,
        y: 4.0,
        blur: 8.0,
        spread: 1.0,
        color: Color::rgba(0, 0, 0, 255),
    };
    let op = Op::Shadow {
        rect: Rect::new(50.0, 30.0, 40.0, 20.0),
        radii: zelazo_scene::Radii::all(6.0),
        shadow,
    };
    let extent = op.extent();
    let (instances, _) = built(vec![command(None, op)]);
    assert_eq!(instances[0].bounds, [extent.x, extent.y, extent.width, extent.height]);
    assert_eq!(instances[0].shape, [51.0, 33.0, 42.0, 22.0]);
    assert_eq!(instances[0].params, [0.0, 4.0, KIND_SHADOW, 0.0]);
    assert_eq!(instances[0].radii, [7.0; 4], "the radius grown by the spread");
}

#[test]
fn text_becomes_one_quad_per_visible_glyph_at_whole_pixels() {
    let typography = Theme::dark().typography(&"type.body".into()).unwrap();
    let text = |clip| {
        command(
            clip,
            Op::Text {
                ink: None,
                wrap: None,
                raster: zelazo_theme::TextRaster::PLAIN,
                placement: zelazo_ir::TextPlacement::default(),
                rect: Rect::new(10.25, 20.0, 150.0, 20.0),
                text: "ab cd".to_owned(),
                typography: typography.clone(),
                color: Color::rgb(255, 255, 255),
                spans: Vec::new(),
                decoration: zelazo_ir::TextDecoration::NONE,
            },
        )
    };
    let (instances, stats) = built(vec![text(None)]);
    assert_eq!(
        (instances.len(), stats.glyphs),
        (5, 5),
        "the fake atlas has a bitmap for the space too"
    );
    for instance in &instances {
        assert_eq!(instance.params[2], KIND_GLYPH);
        assert_eq!(instance.bounds[0].fract(), 0.0, "{instance:?}");
        assert_eq!((instance.bounds[2], instance.bounds[3]), (6.0, 10.0));
    }
    assert_eq!(
        instances[0].shape[1], 1.0,
        "a quarter pixel to the right is subpixel step 1 of 4"
    );
    let (clipped, _) = built(vec![text(Some(Rect::new(0.0, 0.0, 14.0, 100.0)))]);
    assert!(clipped.len() < 5 && !clipped.is_empty(), "{}", clipped.len()); // A glyph is cut to the bounds of its text, so lines that reach past the box are not painted.
    let bounds = text(None).bounds().unwrap();
    assert_eq!(instances[0].clip, [bounds.x, bounds.y, bounds.right(), bounds.bottom()]);
}

#[test]
fn glyph_positions_round_to_the_nearest_subpixel_step() {
    assert_eq!(split(10.0, 4), (10.0, 0));
    assert_eq!(split(10.3, 4), (10.0, 1));
    assert_eq!(split(10.5, 4), (10.0, 2));
    assert_eq!(split(10.9, 4), (11.0, 0));
    assert_eq!(split(-0.25, 4), (-1.0, 3));
    assert_eq!(split(10.3, 8), (10.0, 2));
}

#[test]
fn a_full_atlas_stops_the_build() {
    let typography = Theme::dark().typography(&"type.body".into()).unwrap();
    let list = DisplayList::from_iter([command(
        None,
        Op::Text {
            ink: None,
            wrap: None,
            raster: zelazo_theme::TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect: Rect::new(0.0, 0.0, 100.0, 20.0),
            text: "a".to_owned(),
            typography,
            color: Color::rgb(0, 0, 0),
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        },
    )]);
    assert_eq!(
        build(
            &list,
            WINDOW,
            &SharedText::new(),
            &mut Fake { full: true },
            &mut Quads::default()
        ),
        Err(AtlasFull)
    );
}

#[test]
fn a_video_waiting_for_its_first_frame_is_no_quad_and_not_missing() {
    let rect = Rect::new(0.0, 0.0, 30.0, 40.0);
    let video = |source: &str| {
        command(
            None,
            Op::Video {
                rect,
                source: source.to_owned(),
                fit: zelazo_ir::MediaFit::Fill,
                tint: zelazo_theme::Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        )
    };
    let (quads, stats) = built_quads(vec![video("camera"), video("gone")]);
    assert_eq!(stats.missing_media, 1, "only the stream nobody announced");
    assert_eq!(quads.instances.len(), 1);
    assert_eq!(quads.instances[0].params[2], KIND_FILL);
}

#[test]
fn a_covering_video_is_a_larger_picture_within_the_bounds_of_its_box() {
    let rect = Rect::new(0.0, 0.0, 80.0, 40.0);
    let (quads, _) = built_quads(vec![command(
        None,
        Op::Video {
            rect,
            source: "a".to_owned(),
            fit: zelazo_ir::MediaFit::Cover,
            tint: zelazo_theme::Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    )]);
    let [quad] = quads.instances[..] else {
        panic!("one quad")
    };
    assert_eq!(
        quad.shape,
        [0.0, -10.0, 80.0, 60.0],
        "the 4:3 picture is cut at the top and bottom"
    );
    assert_eq!(quad.bounds, [0.0, 0.0, 80.0, 40.0]);
}

struct Recording {
    inner: Fake,
    drawn: Vec<(f32, f32)>,
}

impl Resources for Recording {
    fn glyph(&mut self, key: GlyphKey, face: &FontFace, size: f32) -> Result<Glyph, AtlasFull> {
        self.inner.glyph(key, face, size)
    }

    fn triangles(&mut self, hash: u64, points: &[[f32; 2]]) -> std::sync::Arc<[Triangle]> {
        self.inner.triangles(hash, points)
    }

    fn media(
        &mut self,
        kind: MediaKind,
        source: &str,
        sampling: zelazo_ir::Sampling,
        drawn: (f32, f32),
    ) -> Option<u32> {
        self.drawn.push(drawn);
        self.inner.media(kind, source, sampling, drawn)
    }

    fn media_size(&self, kind: MediaKind, source: &str, drawn: (f32, f32)) -> Option<(u32, u32)> {
        self.inner.media_size(kind, source, drawn)
    }
}

#[test]
fn an_image_picks_its_level_from_the_picture_placed_by_its_fit() {
    let image = |fit| {
        command(
            None,
            Op::Image {
                rect: Rect::new(0.0, 0.0, 40.0, 60.0),
                source: "a".to_owned(),
                fit,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            },
        )
    };
    let mut resources = Recording {
        inner: Fake { full: false },
        drawn: Vec::new(),
    };
    let list = DisplayList::from_iter(vec![
        image(zelazo_ir::MediaFit::Fill),
        image(zelazo_ir::MediaFit::Contain),
        image(zelazo_ir::MediaFit::Cover),
    ]);
    build(&list, WINDOW, &SharedText::new(), &mut resources, &mut Quads::default()).unwrap();
    // The fake picture is 8x6 in a 40x60 box: contained 40x30, covered 80x60.
    assert_eq!(resources.drawn, [(40.0, 60.0), (40.0, 30.0), (80.0, 60.0)]);
}
