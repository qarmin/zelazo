//! Drawing moved and scaled: `Style::translate` and `Style::scale` of a node apply to the commands of its subtree, a
//! node with a motion of its own moves its subtree to a new transform over time.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_theme::{Motion, Shadow, Typography};

use crate::op::{Command, Op, Turning};

/// The advances of a line set at another size add up to its width times the scale only to the last digits of an f32: a
/// line as wide as its box would break or be cut. So much more room, as a share of the width, keeps it whole.
const ROUNDING_ROOM: f32 = 1.0e-5;

/// A point `p` goes to `p * scale + (x, y)`: moving and scaling, no turning or stretching.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Similarity {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

impl Default for Similarity {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// `Op::Text::wrap` of a text in a box `width` wide drawn `factor` times larger.
fn wrap_room(wrap: Option<f32>, width: f32, factor: f32) -> Option<f32> {
    if factor.to_bits() == 1.0_f32.to_bits() {
        return wrap;
    }
    Some(wrap.unwrap_or(width) * factor * (1.0 + ROUNDING_ROOM))
}

impl Similarity {
    pub const IDENTITY: Self = Self {
        scale: 1.0,
        x: 0.0,
        y: 0.0,
    };

    pub fn scaling(scale: f32) -> Self {
        Self { scale, x: 0.0, y: 0.0 }
    }

    /// A node's own transform: moved by `(x, y)` and scaled by `scale` about the middle of `rect`.
    pub fn of_box(transform: zelazo_ir::Transform, rect: Rect) -> Self {
        let scale = transform.scale.0;
        let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        Self {
            scale,
            x: cx - cx * scale + transform.x.0,
            y: cy - cy * scale + transform.y.0,
        }
    }

    pub fn is_identity(self) -> bool {
        self.same(Self::IDENTITY)
    }

    /// Equal to the bit, so a remembered scene sees a change of a hair.
    pub fn same(self, other: Self) -> bool {
        self.scale.to_bits() == other.scale.to_bits()
            && self.x.to_bits() == other.x.to_bits()
            && self.y.to_bits() == other.y.to_bits()
    }

    /// `self` after `inner`: `inner` is applied first.
    #[must_use]
    pub fn then_after(self, inner: Self) -> Self {
        Self {
            scale: self.scale * inner.scale,
            x: inner.x * self.scale + self.x,
            y: inner.y * self.scale + self.y,
        }
    }

    #[must_use]
    pub fn inverse(self) -> Self {
        let scale = if self.scale == 0.0 { 1.0 } else { self.scale };
        Self {
            scale: 1.0 / scale,
            x: -self.x / scale,
            y: -self.y / scale,
        }
    }

    /// Between `self` at 0 and `to` at 1; a spring can take `amount` past 1.
    #[must_use]
    pub fn mix(self, to: Self, amount: f32) -> Self {
        let between = |a: f32, b: f32| a + (b - a) * amount;
        Self {
            scale: between(self.scale, to.scale),
            x: between(self.x, to.x),
            y: between(self.y, to.y),
        }
    }

    pub fn point(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x * self.scale + self.x, y * self.scale + self.y]
    }

    pub fn rect(self, rect: Rect) -> Rect {
        let [x, y] = self.point([rect.x, rect.y]);
        Rect::new(x, y, rect.width * self.scale, rect.height * self.scale)
    }
}

/// A node above a command whose transform moves with a motion: what is above it, its transform as the scene drew it,
/// and the clip that holds the node from outside.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Owner {
    pub key: NodeKey,
    pub outer: Similarity,
    pub own: Similarity,
    #[serde(skip, default = "no_motion")]
    pub motion: Motion,
    pub clip_above: Option<Rect>,
    /// Where the node is drawn when it appears, instead of `own`, before it moves there.
    #[serde(skip)]
    pub enter: Option<Similarity>,
    /// The laid out box of a node that travels (`Style::travels`): when it is another one in the next frame, the
    /// node goes there from this one.
    #[serde(skip)]
    pub place: Option<Rect>,
}

fn no_motion() -> Motion {
    Motion::None
}

/// The owners above a command, the nearest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub owners: Vec<Owner>,
}

impl Moved {
    /// The chain of a node below `above`, with `owner` in front when the node is one.
    pub(crate) fn under(above: Option<&Arc<Self>>, owner: Option<Owner>) -> Option<Arc<Self>> {
        match owner {
            Some(owner) => {
                let mut owners = vec![owner];
                owners.extend(above.iter().flat_map(|moved| moved.owners.iter().cloned()));
                Some(Arc::new(Self { owners }))
            }
            None => above.cloned(),
        }
    }

    /// The same chain on a display `factor` times larger.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        let scale = Similarity::scaling(factor);
        let conjugate = |t: Similarity| scale.then_after(t).then_after(scale.inverse());
        Self {
            owners: self
                .owners
                .iter()
                .map(|owner| Owner {
                    outer: conjugate(owner.outer),
                    own: conjugate(owner.own),
                    enter: owner.enter.map(conjugate),
                    place: owner.place.map(|place| scale.rect(place)),
                    clip_above: owner.clip_above.map(|clip| scale.rect(clip)),
                    ..owner.clone()
                })
                .collect(),
        }
    }
}

/// The clip of a command of a node drawn moved by `t`: the clips inside the moved subtree move with it, the clip that
/// holds it from outside (`clip_above`) stays.
pub(crate) fn moved_clip(clip: Option<Rect>, t: Similarity, clip_above: Option<Rect>) -> Option<Rect> {
    if clip == clip_above {
        return clip;
    }
    let moved = clip.map(|clip| t.rect(clip));
    match (moved, clip_above) {
        (Some(moved), Some(above)) => Some(moved.intersect(above).unwrap_or(Rect::new(above.x, above.y, 0.0, 0.0))),
        (moved, None) => moved,
        (None, above) => above,
    }
}

impl Op {
    /// The same drawing moved and scaled by `t`.
    #[must_use]
    pub fn transformed(&self, t: Similarity) -> Self {
        let factor = t.scale;
        let point = |[x, y]: [f32; 2]| t.point([x, y]);
        match self {
            Self::Shadow {
                rect: at,
                radii,
                shadow,
            } => Self::Shadow {
                rect: t.rect(*at),
                radii: radii.map(|radius| radius * factor),
                shadow: Shadow {
                    x: shadow.x * factor,
                    y: shadow.y * factor,
                    blur: shadow.blur * factor,
                    spread: shadow.spread * factor,
                    color: shadow.color,
                },
            },
            Self::Backdrop {
                rect: at,
                radii,
                blur,
                tint,
            } => Self::Backdrop {
                rect: t.rect(*at),
                radii: radii.map(|radius| radius * factor),
                blur: blur * factor,
                tint: *tint,
            },
            Self::Fill { rect: at, radii, color } => Self::Fill {
                rect: t.rect(*at),
                radii: radii.map(|radius| radius * factor),
                color: *color,
            },
            Self::Stroke {
                rect: at,
                radii,
                width,
                color,
            } => Self::Stroke {
                rect: t.rect(*at),
                radii: radii.map(|radius| radius * factor),
                width: width * factor,
                color: *color,
            },
            Self::Text {
                rect: at,
                wrap,
                text,
                typography,
                placement,
                color,
                spans,
                raster,
                decoration,
                ink,
            } => Self::Text {
                wrap: wrap_room(*wrap, at.width, factor),
                ink: ink.map(|ink| ink.scaled(factor)),
                raster: *raster,
                decoration: *decoration,
                spans: spans.clone(),
                rect: t.rect(*at),
                text: text.clone(),
                placement: *placement,
                typography: Typography {
                    size: typography.size * factor,
                    line_height: typography.line_height * factor,
                    letter_spacing: typography.letter_spacing * factor,
                    advances: typography.advances.scaled(factor),
                    ..typography.clone()
                },
                color: *color,
            },
            Self::Image {
                rect: at,
                source,
                fit,
                tint,
                sampling,
            } => Self::Image {
                rect: t.rect(*at),
                source: source.clone(),
                fit: *fit,
                tint: *tint,
                sampling: *sampling,
            },
            Self::Video {
                rect: at,
                source,
                fit,
                tint,
                sampling,
            } => Self::Video {
                rect: t.rect(*at),
                source: source.clone(),
                fit: *fit,
                tint: *tint,
                sampling: *sampling,
            },
            Self::Canvas { rect: at, source, tint } => Self::Canvas {
                rect: t.rect(*at),
                source: source.clone(),
                tint: *tint,
            },
            Self::Gradient {
                rect: at,
                radii,
                stops,
                angle,
                shape,
            } => Self::Gradient {
                rect: t.rect(*at),
                radii: radii.map(|radius| radius * factor),
                stops: stops.clone(),
                angle: *angle,
                shape: *shape,
            },
            Self::Polygon {
                rect: at,
                points,
                color,
            } => Self::Polygon {
                rect: t.rect(*at),
                points: points.iter().copied().map(point).collect(),
                color: *color,
            },
            Self::Polyline {
                rect: at,
                points,
                width,
                closed,
                breaks,
                cap,
                dash,
                color,
                turning,
            } => Self::Polyline {
                rect: t.rect(*at),
                points: points.iter().copied().map(point).collect(),
                width: width * factor,
                closed: *closed,
                breaks: breaks.clone(),
                cap: *cap,
                dash: dash.map(|lengths| lengths.map(|length| length * factor)),
                color: *color,
                turning: turning.map(|turning| Turning {
                    center: point(turning.center),
                    width: turning.width * factor,
                    ..turning
                }),
            },
            Self::Turned {
                angle,
                center,
                commands,
                ..
            } => {
                let commands: Vec<Arc<Command>> = commands
                    .iter()
                    .map(|command| {
                        let mut moved = Command::new(
                            command.key.clone(),
                            command.part,
                            command.clip.map(|clip| t.rect(clip)),
                            command.op.transformed(t),
                        )
                        .rounded_clip(command.clip_radii.map(|radius| radius * factor));
                        moved.moved.clone_from(&command.moved);
                        Arc::new(moved)
                    })
                    .collect();
                let center = point(*center);
                Self::Turned {
                    rect: crate::turn::turned_rect(&commands, *angle, center),
                    angle: *angle,
                    center,
                    commands,
                }
            }
        }
    }
}
