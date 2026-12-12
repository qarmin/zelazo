use bytemuck::{Pod, Zeroable};
use zelazo_ir::{MediaFit, Sampling};
use zelazo_layout::Rect;
use zelazo_scene::{Command, Op, Radii, glyph_color};
use zelazo_text::{FontFace, SharedText, decoration_bars};
use zelazo_theme::Color;

use crate::scene::atlas::{Glyph, GlyphKey};
use crate::scene::backdrop::{Job, backdrop_quad};
use crate::scene::big_glyphs::BigGlyph;
use crate::scene::pixels::MediaKind;
use crate::scene::shapes::{Triangle, fill_triangles, segments};

pub(crate) const KIND_FILL: f32 = 0.0;
pub(crate) const KIND_STROKE: f32 = 1.0;
pub(crate) const KIND_SHADOW: f32 = 2.0;
pub(crate) const KIND_GLYPH: f32 = 3.0;
pub(crate) const KIND_MEDIA: f32 = 4.0;
pub(crate) const KIND_SEGMENT: f32 = 5.0;
pub(crate) const KIND_TRIANGLE: f32 = 6.0;
pub(crate) const KIND_GRADIENT: f32 = 7.0;

/// A clip that cuts nothing, for commands without one.
const UNCLIPPED: [f32; 4] = [-1.0e7, -1.0e7, 1.0e7, 1.0e7];

/// What the CPU renderer paints where an image, video or canvas has no pixels.
const PLACEHOLDER: Color = Color::rgba(255, 0, 255, 90);

/// One quad of the scene pass, laid out as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub(crate) struct Instance {
    /// The pixels the quad covers: x, y, width, height.
    pub bounds: [f32; 4],
    /// The box whose distance field is drawn, or the glyph's corner in the atlas.
    pub shape: [f32; 4],
    /// Left, top, right, bottom of the clip.
    pub clip: [f32; 4],
    /// Premultiplied RGBA; what the pixels of an image are multiplied by.
    pub color: [f32; 4],
    /// Stroke width or blur sigma in y, the kind in z; what else a kind needs.
    pub params: [f32; 4],
    /// The radius of each corner of a box, clockwise from the top left; for a segment, the start of the one before it
    /// and 1 + its cut (see `shapes::segments`).
    pub radii: [f32; 4],
    /// The corners of `clip` rounded by a clipping node with round corners (a menu), clockwise from the top left.
    pub clip_radii: [f32; 4],
}

/// A picture's texels in a texture shared with others, and the side of that square texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub side: u32,
}

impl Place {
    /// The params of a media quad: corner and size packed in twelve bits each (the GL vertex shader takes them
    /// apart), the side last; a picture with a texture of its own leaves them zero.
    pub(crate) fn params(place: Option<Self>) -> [f32; 4] {
        place.map_or([0.0, 0.0, KIND_MEDIA, 0.0], |place| {
            let pack = |high: u32, low: u32| (high.min(4095) * 4096 + low.min(4095)) as f32;
            [
                pack(place.x, place.y),
                pack(place.width, place.height),
                KIND_MEDIA,
                place.side as f32,
            ]
        })
    }

    /// The params of a media quad with a texture of its own sampled at its nearest texels: its width and height in
    /// texels, which the shader needs to pick the texel under a pixel exactly, and -1 last.
    pub(crate) fn nearest_params((width, height): (u32, u32)) -> [f32; 4] {
        [width as f32, height as f32, KIND_MEDIA, -1.0]
    }
}

/// The atlas has no room for another glyph; the frame is built again with an empty atlas.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AtlasFull;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuildStats {
    pub drawn: usize,
    pub skipped: usize,
    pub glyphs: usize,
    /// Images, video frames and canvases without pixels, drawn as the placeholder.
    pub missing_media: usize,
}

/// The quads of a frame in paint order, and which of them show a texture (quad index, texture).
#[derive(Debug, Default)]
pub(crate) struct Quads {
    pub instances: Vec<Instance>,
    pub textured: Vec<(u32, u32)>,
}

/// What `build` asks for while it walks the list: a glyph's place in the atlas and the texture of an image.
pub(crate) trait Resources {
    fn glyph(&mut self, key: GlyphKey, face: &FontFace, size: f32) -> Result<Glyph, AtlasFull>;

    /// The texture of the picture of the big glyphs of the text `command` cut to `visible`, and where it lies.
    fn big_glyphs(&mut self, _command: &Command, _glyphs: &[BigGlyph], _visible: Rect) -> Option<(u32, Rect)> {
        None
    }

    /// The texture of the picture of a turned layer (`Op::Turned`), which covers the command's `rect`.
    fn turned(&mut self, _command: &Command) -> Option<u32> {
        None
    }

    /// `drawn` is the size of the box in pixels, which picks the level of an image drawn shrunk.
    fn media(&mut self, kind: MediaKind, source: &str, sampling: Sampling, drawn: (f32, f32)) -> Option<u32>;

    /// Where in a texture it shares with other small pictures the picture of the last `media` lies; `None` when it
    /// has its texture to itself.
    fn shared_place(&self) -> Option<Place> {
        None
    }

    /// The video stream is announced and has no frame yet: it is drawn as nothing, not as a missing texture.
    fn video_waiting(&self, _source: &str) -> bool {
        false
    }

    /// Width and height of the picture of a media command drawn at `drawn` (a video's level), to place it in its box.
    fn media_size(&self, _kind: MediaKind, _source: &str, _drawn: (f32, f32)) -> Option<(u32, u32)> {
        None
    }

    /// The texture a backdrop's quad shows, its blurred box; `None` where the renderer draws no backdrops.
    fn backdrop(&mut self, _job: Job) -> Option<u32> {
        None
    }

    /// The triangles of a polygon, kept while the command with this hash stays.
    fn triangles(&mut self, hash: u64, points: &[[f32; 2]]) -> std::sync::Arc<[Triangle]>;
}

pub(super) fn rect_array(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

pub(super) fn clip_array(clip: Option<Rect>) -> [f32; 4] {
    clip.map_or(UNCLIPPED, |clip| [clip.x, clip.y, clip.right(), clip.bottom()])
}

pub(super) fn premultiplied(color: Color) -> [f32; 4] {
    let alpha = f32::from(color.a) / 255.0;
    let channel = |value: u8| f32::from(value) / 255.0 * alpha;
    [channel(color.r), channel(color.g), channel(color.b), alpha]
}

/// The whole pixels a rectangle touches: only pixels whose centre is inside a quad are drawn, so a quad that ended
/// between pixels would lose its partly covered edge.
pub(super) fn whole_pixels(rect: Rect) -> Rect {
    let (left, top) = (rect.x.floor(), rect.y.floor());
    Rect::new(left, top, rect.right().ceil() - left, rect.bottom().ceil() - top)
}

pub(crate) fn boxed(command: &Command, shape: Rect, color: Color, params: [f32; 4]) -> Instance {
    Instance {
        bounds: rect_array(whole_pixels(command.op.extent())),
        shape: rect_array(shape),
        clip: clip_array(command.clip),
        color: premultiplied(color),
        params,
        radii: [0.0; 4],
        clip_radii: command.clip_radii.array(),
    }
}

/// The round corners of a command's clip that a clip inside it (the box of a text) shares: rounded where its
/// corners lie on the command's, square elsewhere.
fn clip_corners(inner: Rect, command: &Command) -> [f32; 4] {
    let Some(clip) = command.clip.filter(|_| !command.clip_radii.is_square()) else {
        return [0.0; 4];
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let (left, top, right, bottom) = (
        near(inner.x, clip.x),
        near(inner.y, clip.y),
        near(inner.right(), clip.right()),
        near(inner.bottom(), clip.bottom()),
    );
    let [top_left, top_right, bottom_right, bottom_left] = command.clip_radii.array();
    let on = |at: bool, radius: f32| if at { radius } else { 0.0 };
    [
        on(left && top, top_left),
        on(right && top, top_right),
        on(right && bottom, bottom_right),
        on(left && bottom, bottom_left),
    ]
}

fn rounded(command: &Command, shape: Rect, (color, radii): (Color, Radii), params: [f32; 4]) -> Instance {
    Instance {
        radii: radii.array(),
        ..boxed(command, shape, color, params)
    }
}

/// The quad that puts the background back where a part of the frame is painted again.
/// The background of a repainted region, written without blending: the channels as `draw` clears the target to them.
pub(crate) fn background_quad(window: Rect, color: Color) -> Instance {
    let channel = |value: u8| f32::from(value) / 255.0;
    Instance {
        bounds: rect_array(window),
        shape: rect_array(window),
        clip: UNCLIPPED,
        color: [channel(color.r), channel(color.g), channel(color.b), channel(color.a)],
        params: [0.0, 0.0, KIND_FILL, 0.0],
        radii: [0.0; 4],
        clip_radii: [0.0; 4],
    }
}

/// What one command became.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Built {
    /// It can touch the window.
    pub drawn: bool,
    pub glyphs: u32,
    /// Its one quad shows this texture.
    pub texture: Option<u32>,
    /// An image, video frame or canvas without pixels, drawn as the placeholder.
    pub missing_media: bool,
    /// What it became depends on more than the command: the pixels of an image or a video frame, or a cache
    /// that has to hear of it in every frame. It is built again each time.
    pub volatile: bool,
}

impl BuildStats {
    pub(crate) fn add(&mut self, built: &Built) {
        self.drawn += usize::from(built.drawn);
        self.skipped += usize::from(!built.drawn);
        self.glyphs += built.glyphs as usize;
        self.missing_media += usize::from(built.missing_media);
    }

    pub(crate) fn remove(&mut self, built: &Built) {
        self.drawn -= usize::from(built.drawn);
        self.skipped -= usize::from(!built.drawn);
        self.glyphs -= built.glyphs as usize;
        self.missing_media -= usize::from(built.missing_media);
    }
}

/// Turns the display list into quads in paint order. Commands that cannot touch the window are left out.
/// What `KeptQuads::update` must equal, whatever it kept.
#[cfg(test)]
pub(crate) fn build(
    list: &zelazo_scene::DisplayList,
    window: Rect,
    text: &SharedText,
    resources: &mut impl Resources,
    quads: &mut Quads,
) -> Result<BuildStats, AtlasFull> {
    let mut stats = BuildStats::default();
    for command in &list.commands {
        let index = quads.instances.len();
        let built = build_one(command, window, text, resources, &mut quads.instances)?;
        if let (Some(texture), Ok(index)) = (built.texture, u32::try_from(index)) {
            quads.textured.push((index, texture));
        }
        stats.add(&built);
    }
    Ok(stats)
}

/// Appends the quads of one command to `out`; none when it cannot touch the window.
pub(crate) fn build_one(
    command: &Command,
    window: Rect,
    text: &SharedText,
    resources: &mut impl Resources,
    out: &mut Vec<Instance>,
) -> Result<Built, AtlasFull> {
    let mut built = Built::default();
    {
        let Some(bounds) = command.bounds() else {
            return Ok(built);
        };
        let Some(visible) = bounds.intersect(window) else {
            return Ok(built);
        };
        built.drawn = true;
        match &command.op {
            Op::Polyline {
                points,
                width,
                closed,
                cap,
                dash,
                color,
                ..
            } => segments(command, (points, *closed), (*width, *cap, *dash), *color, out),
            Op::Gradient {
                rect,
                radii,
                stops,
                angle,
                shape,
            } => gradient(command, *rect, *radii, stops, (*angle, *shape), out),
            Op::Polygon { points, color, .. } => {
                built.volatile = true;
                let triangles = resources.triangles(command.hash, points);
                fill_triangles(command, &triangles, *color, out);
            }
            Op::Backdrop { .. } => {
                built.volatile = true;
                built.texture = backdrop_quad(command, visible, window, resources, out);
            }
            Op::Turned { rect, .. } => {
                built.volatile = true;
                built.texture = resources.turned(command);
                if built.texture.is_some() {
                    out.push(boxed(
                        command,
                        *rect,
                        Color::white(),
                        Place::params(resources.shared_place()),
                    ));
                }
            }
            Op::Fill { rect, radii, color } => {
                out.push(rounded(command, *rect, (*color, *radii), [0.0, 0.0, KIND_FILL, 0.0]));
            }
            Op::Stroke {
                rect,
                radii,
                width,
                color,
            } => {
                out.push(rounded(
                    command,
                    *rect,
                    (*color, *radii),
                    [0.0, *width, KIND_STROKE, 0.0],
                ));
            }
            Op::Shadow { rect, radii, shadow } => {
                let spread = shadow.spread;
                let shape = Rect::new(
                    rect.x + shadow.x - spread,
                    rect.y + shadow.y - spread,
                    rect.width + 2.0 * spread,
                    rect.height + 2.0 * spread,
                );
                let params = [0.0, shadow.blur / 2.0, KIND_SHADOW, 0.0];
                out.push(rounded(command, shape, (shadow.color, radii.grown(spread)), params));
            }
            Op::Text {
                raster,
                rect,
                wrap,
                text: content,
                typography,
                placement,
                color,
                spans,
                decoration,
                ..
            } => {
                let shaped = text.with(|engine| {
                    engine.shape_placed(content, typography, (rect.width, rect.height, *wrap), *placement)
                });
                // Cut to its bounds, as the CPU renderer cuts it: lines that reach past the box are not painted.
                let clip = clip_array(Some(bounds));
                let clip_radii = clip_corners(bounds, command);
                let plain = premultiplied(*color);
                let bars = decoration_bars(&shaped, (rect.x, rect.y), *decoration);
                let decorate = |out: &mut Vec<Instance>, under: bool| {
                    for bar in bars.iter().filter(|bar| bar.line.under_glyphs() == under) {
                        let at = Rect::new(bar.x, bar.y, bar.width, bar.height);
                        if at.intersect(visible).is_some() {
                            out.push(Instance {
                                bounds: rect_array(at),
                                shape: rect_array(at),
                                clip,
                                color: plain,
                                params: [0.0, 0.0, KIND_FILL, 0.0],
                                radii: [0.0; 4],
                                clip_radii,
                            });
                        }
                    }
                };
                decorate(out, true);
                let mut big = Vec::new();
                for run in &shaped.runs {
                    for glyph in &run.glyphs {
                        let (key, x, y) = glyph_at(run, glyph, (rect.x, rect.y), *raster);
                        let found = match resources.glyph(key, &run.face, run.font_size)? {
                            Glyph::InAtlas(found) => found,
                            Glyph::Blank => continue,
                            Glyph::Big => {
                                let (face, size) = (run.face.clone(), run.font_size);
                                let color = glyph_color(*color, spans, glyph.text);
                                big.push(BigGlyph {
                                    key,
                                    face,
                                    size,
                                    at: (x, y),
                                    color,
                                });
                                continue;
                            }
                        };
                        let bounds = Rect::new(
                            x + found.left as f32,
                            y + found.top as f32,
                            found.width as f32,
                            found.height as f32,
                        );
                        // A long line has most of its glyphs outside the clip; they cost nothing this way.
                        if bounds.intersect(visible).is_none() {
                            continue;
                        }
                        let color = if spans.is_empty() {
                            plain
                        } else {
                            premultiplied(glyph_color(*color, spans, glyph.text))
                        };
                        out.push(Instance {
                            bounds: rect_array(bounds),
                            shape: [found.x as f32, found.y as f32, 0.0, 0.0],
                            clip,
                            color,
                            params: [0.0, 0.0, KIND_GLYPH, 0.0],
                            radii: [0.0; 4],
                            clip_radii,
                        });
                        built.glyphs += 1;
                    }
                }
                if !big.is_empty() {
                    built.volatile = true;
                    if let Some((texture, place)) = resources.big_glyphs(command, &big, visible) {
                        built.texture = Some(texture);
                        built.glyphs += u32::try_from(big.len()).unwrap_or(u32::MAX);
                        out.push(Instance {
                            bounds: rect_array(place),
                            shape: rect_array(place),
                            clip,
                            color: [1.0; 4],
                            params: Place::params(resources.shared_place()),
                            radii: [0.0; 4],
                            clip_radii,
                        });
                    }
                }
                decorate(out, false);
            }
            Op::Image { rect, source, .. } | Op::Video { rect, source, .. } | Op::Canvas { rect, source, .. } => {
                let (kind, tint, fit, sampling) = match &command.op {
                    Op::Video { fit, tint, .. } => (MediaKind::Video, *tint, *fit, Sampling::Linear),
                    Op::Canvas { tint, .. } => (MediaKind::Canvas, *tint, MediaFit::Fill, Sampling::Linear),
                    Op::Image { tint, sampling, .. } => (MediaKind::Image, *tint, MediaFit::Fill, *sampling),
                    _ => (MediaKind::Image, Color::white(), MediaFit::Fill, Sampling::Linear),
                };
                built.volatile = true;
                built.texture = resources.media(kind, source, sampling, (rect.width, rect.height));
                if built.texture.is_some() {
                    // The quad stays within the box (its bounds), the picture placed by `fit` may stick out of it.
                    let size = resources.media_size(kind, source, (rect.width, rect.height));
                    let shape = match size {
                        Some(size) if fit != MediaFit::Fill => {
                            let [x, y, width, height] = fit.place(rect_array(*rect), size);
                            Rect::new(x, y, width, height)
                        }
                        _ => *rect,
                    };
                    let params = match (sampling, resources.shared_place(), size) {
                        (Sampling::Nearest, None, Some(texels)) => Place::nearest_params(texels),
                        (_, place, _) => Place::params(place),
                    };
                    out.push(boxed(command, shape, tint, params));
                } else if kind == MediaKind::Video && resources.video_waiting(source) {
                    built.texture = None;
                } else {
                    built.missing_media = true;
                    out.push(boxed(command, *rect, PLACEHOLDER, [0.0, 0.0, KIND_FILL, 0.0]));
                }
            }
        }
    }
    Ok(built)
}

mod glyphs;
mod gradient;
pub(crate) mod kept;

use self::glyphs::glyph_at;
#[cfg(test)]
use self::glyphs::split;
pub(crate) use self::glyphs::text_glyphs;
use self::gradient::gradient;

#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod tests;
