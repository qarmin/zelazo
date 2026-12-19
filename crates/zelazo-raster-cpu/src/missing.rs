use std::sync::Arc;

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_scene::{Assets, Command, DisplayList, Op};

pub(crate) fn missing_asset(command: &Command) -> Diagnostic {
    let message = format!(
        "{:?} has no image data to draw, a placeholder is shown",
        command.key.as_str()
    );
    Diagnostic::new(Code::MissingAsset, message)
        .hint("register the asset with the renderer, or give the canvas a source")
        .with("node_key", DataValue::Text(command.key.to_string()))
}

/// The diagnostics a render of `list` would give for images, video frames and canvases without usable pixels,
/// for a caller that draws the list some other way (on the GPU) and never asks this renderer.
pub fn missing_assets(list: &DisplayList, assets: &dyn Assets) -> Diagnostics {
    let mut found = Diagnostics::default();
    for command in &list.commands {
        report_missing(command, assets, &mut found);
    }
    found
}

/// Reports `command` when it has no pixels to show, or each command of a turned layer that has none.
fn report_missing(command: &Command, assets: &dyn Assets, found: &mut Diagnostics) {
    if let Op::Turned { commands, .. } = &command.op {
        for command in commands {
            report_missing(command, assets, found);
        }
    } else if !usable(command, assets) {
        found.push(missing_asset(command));
    }
}

/// The command shows no image, video or canvas, or one that has pixels to show.
fn usable(command: &Command, assets: &dyn Assets) -> bool {
    match &command.op {
        Op::Image { source, .. } => assets.image(source).is_some_and(|image| image.is_consistent()),
        Op::Video { source, .. } => assets.video_frame(source).is_some() || assets.video_waiting(source),
        Op::Canvas { source, .. } => assets.canvas(source).is_some_and(|image| image.is_consistent()),
        _ => true,
    }
}

/// `missing_assets` for a list that is mostly the list of the call before: it remembers where that list had its
/// images, videos and canvases, and reads only the commands the two lists do not share at the same place.
#[derive(Default)]
pub struct AssetCheck {
    /// Where the list of the last call shows an image, a video or a canvas, rising.
    media: Vec<usize>,
    /// How many commands that list had.
    checked: usize,
}

impl AssetCheck {
    /// `checked` is the list of the last call, when the caller still has it.
    pub fn missing_assets(
        &mut self,
        list: &DisplayList,
        checked: Option<&DisplayList>,
        assets: &dyn Assets,
    ) -> Diagnostics {
        self.note(list, checked);
        self.missing(list, assets)
    }

    /// Finds where `list` shows an image, a video, a canvas or a turned layer; `checked` is the list of the last
    /// call, when the caller still has it.
    pub fn note(&mut self, list: &DisplayList, checked: Option<&DisplayList>) {
        let checked = checked.filter(|checked| checked.commands.len() == self.checked);
        let mut before = self.media.iter().copied().peekable();
        let mut media = Vec::with_capacity(self.media.len());
        for (place, command) in list.commands.iter().enumerate() {
            let shared = checked
                .and_then(|checked| checked.commands.get(place))
                .is_some_and(|before| Arc::ptr_eq(before, command));
            let shows_media = if shared {
                while before.next_if(|&at| at < place).is_some() {}
                before.peek() == Some(&place)
            } else {
                matches!(
                    command.op,
                    Op::Image { .. } | Op::Video { .. } | Op::Canvas { .. } | Op::Turned { .. }
                )
            };
            if shows_media {
                media.push(place);
            }
        }
        self.media = media;
        self.checked = list.commands.len();
    }

    /// Where the list of the last `note` shows an image, a video, a canvas or a turned layer, rising.
    pub fn places(&self) -> &[usize] {
        &self.media
    }

    /// The media of the list of the last `note` without usable pixels.
    pub fn missing(&self, list: &DisplayList, assets: &dyn Assets) -> Diagnostics {
        let mut found = Diagnostics::default();
        for command in self.media.iter().filter_map(|&place| list.commands.get(place)) {
            report_missing(command, assets, &mut found);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;
    use zelazo_layout::Rect;
    use zelazo_scene::{NoAssets, Part};
    use zelazo_theme::Color;

    use super::*;

    fn command(place: usize, media: bool) -> Arc<Command> {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        let op = if media {
            Op::Image {
                rect,
                source: format!("image {place}"),
                fit: zelazo_ir::MediaFit::Fill,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            }
        } else {
            Op::Fill {
                rect,
                radii: zelazo_scene::Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            }
        };
        Arc::new(Command::new(
            NodeKey::new(format!("node {place}")),
            Part::Fill,
            None,
            op,
        ))
    }

    #[test]
    fn a_check_that_remembers_the_last_list_reports_what_the_check_of_the_whole_list_reports() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut below = move |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % bound as u64) as usize
        };
        let mut commands: Vec<Arc<Command>> = (0..12).map(|place| command(place, place % 3 == 0)).collect();
        let mut check = AssetCheck::default();
        let mut last: Option<DisplayList> = None;
        for step in 0..300 {
            for _ in 0..below(3) {
                let at = below(commands.len() + 1);
                let new = command(step * 10 + at, below(3) == 0);
                match below(3) {
                    0 => commands.insert(at, new),
                    1 if at < commands.len() => drop(commands.remove(at)),
                    _ if at < commands.len() => commands[at] = new,
                    _ => {}
                }
            }
            let list = DisplayList {
                commands: commands.clone(),
            };
            // Now and then the caller no longer has the last list.
            let checked = last.as_ref().filter(|_| below(10) != 0);
            assert_eq!(
                check.missing_assets(&list, checked, &NoAssets),
                missing_assets(&list, &NoAssets),
                "step {step}"
            );
            last = Some(list);
        }
    }
}
