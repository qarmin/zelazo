//! The pictures of turned layers (`Op::Turned`): the commands drawn upright by a renderer of their own, then turned
//! with bilinear sampling into the whole pixels the command covers. The GPU renderers show the same pictures, so a
//! turned subtree looks the same on all of them.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use zelazo_ir::{Diagnostics, NodeKey};
use zelazo_layout::Rect;
use zelazo_scene::{Assets, Command, DisplayList, Op, Rgba8Image, Similarity};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use crate::frame::MAX_SIDE;
use crate::renderer::CpuRenderer;

struct Kept {
    hash: u64,
    image: Arc<Rgba8Image>,
    /// What drawing the layer reported, told again each time it is shown.
    found: Diagnostics,
    used: u64,
}

/// The pictures of the turned layers drawn in the last frame, so a layer that stays is not drawn again.
pub struct TurnedPictures {
    text: SharedText,
    /// Made when the first turned layer is drawn.
    upright: Option<Box<CpuRenderer>>,
    kept: FxHashMap<NodeKey, Kept>,
    frame: u64,
}

impl TurnedPictures {
    pub fn new(text: SharedText) -> Self {
        Self {
            text,
            upright: None,
            kept: FxHashMap::default(),
            frame: 0,
        }
    }

    pub fn begin_frame(&mut self) {
        let last = self.frame;
        self.kept.retain(|_, kept| kept.used == last);
        self.frame += 1;
    }

    /// The picture of a turned command, straight RGBA covering its `rect`, and what drawing its commands reported
    /// (an image without pixels); `None` for another command or a layer too large to draw.
    pub fn picture(&mut self, command: &Command, assets: &dyn Assets) -> Option<(Arc<Rgba8Image>, Diagnostics)> {
        let Op::Turned {
            rect,
            angle,
            center,
            commands,
        } = &command.op
        else {
            return None;
        };
        let frame = self.frame;
        if let Some(kept) = self.kept.get_mut(&command.key)
            && kept.hash == command.hash
        {
            kept.used = frame;
            return Some((Arc::clone(&kept.image), kept.found.clone()));
        }
        let text = &self.text;
        let upright = self
            .upright
            .get_or_insert_with(|| Box::new(CpuRenderer::new(text.clone())));
        let (image, found) = draw_turned(upright, (*rect, *angle, *center), commands, assets)?;
        let image = Arc::new(image);
        let kept = Kept {
            hash: command.hash,
            image: Arc::clone(&image),
            found: found.clone(),
            used: frame,
        };
        self.kept.insert(command.key.clone(), kept);
        Some((image, found))
    }
}

fn draw_turned(
    upright: &mut CpuRenderer,
    (rect, angle, [x, y]): (Rect, f32, [f32; 2]),
    commands: &[Arc<Command>],
    assets: &dyn Assets,
) -> Option<(Rgba8Image, Diagnostics)> {
    let side = |length: f32| (length > 0.0 && length <= MAX_SIDE as f32).then_some(length as u32);
    let (width, height) = (side(rect.width)?, side(rect.height)?);
    let held = commands
        .iter()
        .filter_map(|command| command.bounds())
        .reduce(zelazo_scene::union)?;
    // A pixel of nothing around the layer, which bilinear sampling blends its edges into: tiny-skia draws a pixmap
    // without smoothing the edges of its quad.
    let (left, top) = (held.x.floor() - 1.0, held.y.floor() - 1.0);
    let upright_width = side(held.right().ceil() + 1.0 - left)?;
    let upright_height = side(held.bottom().ceil() + 1.0 - top)?;
    let shift = Similarity {
        scale: 1.0,
        x: -left,
        y: -top,
    };
    let list = DisplayList {
        commands: commands.iter().map(|command| Arc::new(moved(command, shift))).collect(),
    };
    let drawn = upright
        .render(&list, upright_width, upright_height, Color::rgba(0, 0, 0, 0), assets)
        .ok()?;
    let mut turned = Pixmap::new(width, height)?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    let place = Transform::from_translate(left, top)
        .post_concat(Transform::from_rotate_at(angle, x, y))
        .post_translate(-rect.x, -rect.y);
    turned.draw_pixmap(0, 0, drawn.frame.pixmap().as_ref(), &paint, place, None);
    let data = turned
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let straight = pixel.demultiply();
            [straight.red(), straight.green(), straight.blue(), straight.alpha()]
        })
        .collect();
    Some((Rgba8Image { width, height, data }, drawn.diagnostics))
}

fn moved(command: &Command, shift: Similarity) -> Command {
    let mut moved = Command::new(
        command.key.clone(),
        command.part,
        command.clip.map(|clip| shift.rect(clip)),
        command.op.transformed(shift),
    )
    .rounded_clip(command.clip_radii);
    moved.moved.clone_from(&command.moved);
    moved
}
