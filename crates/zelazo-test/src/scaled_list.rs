//! The display list at a display scale other than 1, kept between frames: a command the scene kept is scaled once,
//! not again in every frame, and the frame's list is written into the list of an earlier frame.

use std::sync::Arc;

use zelazo_scene::{Command, Op, scaled_command, unshared, write_shared};

/// The scene's list of the last frame, and the same scaled (before animations, which change the frame's copy).
#[derive(Default)]
pub(crate) struct ScaledList {
    factor: Option<u32>,
    unscaled: Vec<Arc<Command>>,
    scaled: Vec<Arc<Command>>,
}

impl ScaledList {
    /// `list` scaled by `factor`, an image renamed as `rename` says, written into `spare`; and the scene's list of the
    /// last frame, no longer needed here, which the scene may write its next list into.
    pub(crate) fn scale(
        &mut self,
        list: Vec<Arc<Command>>,
        factor: f32,
        rename: impl Fn(&str) -> Option<String>,
        spare: Option<Vec<Arc<Command>>>,
    ) -> (Vec<Arc<Command>>, Vec<Arc<Command>>) {
        let scale = |command: &Arc<Command>| -> Arc<Command> {
            let scaled = scaled_command(command, factor);
            let Op::Image {
                rect,
                source,
                fit,
                tint,
                sampling,
            } = &scaled.op
            else {
                return scaled;
            };
            let Some(source) = rename(source) else {
                return scaled;
            };
            let op = Op::Image {
                rect: *rect,
                source,
                fit: *fit,
                tint: *tint,
                sampling: *sampling,
            };
            let mut renamed =
                Command::new(scaled.key.clone(), scaled.part, scaled.clip, op).rounded_clip(scaled.clip_radii);
            renamed.moved.clone_from(&scaled.moved);
            Arc::new(renamed)
        };
        // Another scale, or nodes that came or went: every command is scaled again.
        if self.factor != Some(factor.to_bits()) || self.unscaled.len() != list.len() {
            self.factor = Some(factor.to_bits());
            self.scaled = list.iter().map(scale).collect();
        } else {
            let changed: Vec<usize> = unshared(&self.unscaled, &list).collect();
            for index in changed {
                if let (Some(slot), Some(command)) = (self.scaled.get_mut(index), list.get(index)) {
                    *slot = scale(command);
                }
            }
        }
        let used = std::mem::replace(&mut self.unscaled, list);
        let mut out = spare.unwrap_or_default();
        let mut written = 0;
        write_shared(&mut out, &mut written, &self.scaled);
        out.truncate(written);
        (out, used)
    }
}
