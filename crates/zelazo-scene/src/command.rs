//! One drawing of the display list: what to draw, where it may paint, and the node and part it belongs to.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_theme::Color;

use crate::{
    SpanPaint,
    fingerprint::Fingerprint,
    op::{Op, Part},
    paint::{self, Paint},
    radii::Radii,
    transform::Moved,
    turn::Turn,
};

fn square(radii: &Radii) -> bool {
    radii.is_square()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub key: NodeKey,
    pub part: Part,
    /// Region the command may paint into, already the intersection of every clip above its node.
    pub clip: Option<Rect>,
    /// The corners of `clip` rounded by a clipping node above with round corners (a menu, a dialog); square when none.
    #[serde(default, skip_serializing_if = "square")]
    pub clip_radii: Radii,
    /// Hash of the clip and the operation; equal hashes under one key and part mean nothing needs repainting.
    pub hash: u64,
    pub op: Op,
    /// The nodes above whose transform moves with a motion, for the animator; already drawn at their targets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Arc<Moved>>,
    /// The nearest turned node above, while the scene is built; the list it hands on holds the command in an
    /// `Op::Turned` instead.
    #[serde(skip)]
    pub turn: Option<Arc<Turn>>,
}

impl Command {
    pub fn new(key: NodeKey, part: Part, clip: Option<Rect>, op: Op) -> Self {
        let mut hasher = Fingerprint::new();
        hasher.optional_rect(clip);
        op.fingerprint(&mut hasher);
        Self {
            key,
            part,
            clip,
            clip_radii: Radii::ZERO,
            hash: hasher.finish(),
            op,
            moved: None,
            turn: None,
        }
    }

    /// The same command with the corners of its clip rounded by `radii`.
    #[must_use]
    pub fn rounded_clip(mut self, radii: Radii) -> Self {
        // A square clip adds nothing to the hash: most commands keep the one `new` worked out.
        if radii.is_square() && self.clip_radii.is_square() {
            return self;
        }
        self.clip_radii = radii;
        self.rehash();
        self
    }

    /// Multiplies the alpha of everything the command draws by `opacity`: its color or tint, every stop of a gradient.
    pub fn fade(&mut self, opacity: f32) {
        let fade = |color: Color| Color {
            a: (f32::from(color.a) * opacity).round() as u8,
            ..color
        };
        if let Op::Gradient { stops, .. } = &mut self.op {
            for stop in stops.iter_mut() {
                *stop = fade(*stop);
            }
            self.rehash();
        } else if let Op::Turned { commands, .. } = &mut self.op {
            for command in commands {
                Arc::make_mut(command).fade(opacity);
            }
            self.rehash();
        } else {
            self.recolor(fade);
        }
    }

    pub(crate) fn rehash(&mut self) {
        let mut hasher = Fingerprint::new();
        hasher.optional_rect(self.clip);
        if !self.clip_radii.is_square() {
            hasher.radii(self.clip_radii);
        }
        self.op.fingerprint(&mut hasher);
        self.hash = hasher.finish();
    }

    /// Paints with `paint` instead, the stops of a gradient with those of another.
    pub(crate) fn repaint(&mut self, paint: Paint) {
        match (paint, &mut self.op) {
            (Paint::One(color), _) => drop(self.recolor(|_| color)),
            (Paint::Stops(new), Op::Gradient { stops, .. }) => {
                *stops = new;
                self.rehash();
            }
            (Paint::Stops(_), _) => {}
        }
    }

    /// Changes the color of a fill, stroke, text, line, polygon, shadow, image, video or canvas, and the hash with it:
    /// a color changed behind the hash's back would leave the diff seeing nothing to repaint. False for an op without
    /// a color.
    pub fn recolor(&mut self, change: impl FnOnce(Color) -> Color) -> bool {
        let Some(color) = paint::color_of(&mut self.op) else {
            return false;
        };
        let before = *color;
        let changed = change(before);
        if changed != before {
            *color = changed;
            // Spans keep their own colors and follow only a fade of the whole text.
            if let Op::Text { spans, .. } = &mut self.op
                && before.a > 0
            {
                let share = f32::from(changed.a) / f32::from(before.a);
                for color in spans.iter_mut().flat_map(SpanPaint::colors) {
                    color.a = (f32::from(color.a) * share).round().min(255.0) as u8;
                }
            }
            self.rehash();
        }
        true
    }

    /// The part of the screen this command can change, or `None` when its clip hides it entirely.
    pub fn bounds(&self) -> Option<Rect> {
        let extent = self.op.extent();
        match self.clip {
            Some(clip) => extent.intersect(clip),
            None => (!extent.is_empty()).then_some(extent),
        }
    }
}
