//! The debug overlay of a session's window as a display list.

use zelazo_app::App;
use zelazo_ir::tokens::typography;
use zelazo_layout::Rect;
use zelazo_scene::DisplayList;
use zelazo_test::SlowFrames;
use zelazo_theme::Typography;

use super::Session;
use crate::overlay::{Faults, Made, overlay};

impl<A: App> Session<A> {
    pub(super) fn overlay_for(&self, damage: Option<&[Rect]>) -> Option<DisplayList> {
        let shown = self.debug_overlay.then(|| self.overlay_list(damage)).flatten();
        match (shown, self.pick_list()) {
            (Some(mut list), Some(outline)) => {
                list.commands.extend(outline.commands);
                Some(list)
            }
            (list, outline) => list.or(outline),
        }
    }

    /// The typography of what is drawn over the application.
    pub(super) fn overlay_type(&self) -> Option<Typography> {
        let theme = self.harness().runtime().theme();
        theme
            .typography(&typography::MONO.into())
            .or_else(|_| theme.typography(&typography::BODY.into()))
            .ok()
    }

    /// The window in units of layout.
    pub(super) fn layout_size(&self) -> (u32, u32) {
        let harness = self.harness();
        let ((width, height), scale) = (harness.window(), harness.scale_factor());
        ((width as f32 / scale) as u32, (height as f32 / scale) as u32)
    }

    /// The debug overlay over a frame that repainted `damage`, in physical pixels, whether it is shown or not.
    pub fn overlay_list(&self, damage: Option<&[Rect]>) -> Option<DisplayList> {
        let harness = self.harness();
        let scale = harness.scale_factor();
        let logical = |r: &Rect| Rect::new(r.x / scale, r.y / scale, r.width / scale, r.height / scale);
        let damage: Option<Vec<Rect>> = damage.map(|regions| regions.iter().map(logical).collect());
        // Laid out in units of layout like the application, then enlarged with it.
        let made = harness.last_kept().map(|(kept, nodes, commands)| Made {
            kept,
            nodes,
            commands,
            causes: harness.frame_causes().to_string(),
            slow: slow_line(harness.slow_frames()),
        });
        let mut list = DisplayList::from_iter(self.fault_marks());
        let marks: Vec<Rect> = list.commands.iter().map(|command| command.op.rect()).collect();
        let panel = overlay(
            &self.counters,
            made,
            damage.as_deref(),
            &Faults {
                lines: self.fault_lines(),
                marks: &marks,
            },
            self.layout_size(),
            &self.overlay_type()?,
            &harness.text_engine(),
        );
        list.commands.extend(panel.commands);
        Some(if scale.to_bits() == 1.0_f32.to_bits() {
            list
        } else {
            list.scaled(scale)
        })
    }
}

/// Empty while every frame came in time.
fn slow_line(found: &SlowFrames) -> String {
    found.slowest.first().map_or(String::new(), |worst| {
        format!(
            "slow {} of {}  worst {:.1} ms: {}",
            found.over_budget,
            found.frames,
            worst.held_us() as f64 / 1000.0,
            worst.blame
        )
    })
}
