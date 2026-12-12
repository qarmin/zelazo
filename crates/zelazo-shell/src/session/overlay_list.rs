//! The debug overlay of a session's window as a display list.

use zelazo_app::App;
use zelazo_ir::tokens::typography;
use zelazo_layout::Rect;
use zelazo_scene::DisplayList;

use super::Session;
use crate::overlay::{Made, overlay};

impl<A: App> Session<A> {
    pub(super) fn overlay_for(&self, damage: Option<&[Rect]>) -> Option<DisplayList> {
        self.debug_overlay.then(|| self.overlay_list(damage)).flatten()
    }

    /// The debug overlay over a frame that repainted `damage`, in physical pixels, whether it is shown or not.
    pub fn overlay_list(&self, damage: Option<&[Rect]>) -> Option<DisplayList> {
        let harness = self.harness();
        let scale = harness.scale_factor();
        let logical = |r: &Rect| Rect::new(r.x / scale, r.y / scale, r.width / scale, r.height / scale);
        let damage: Option<Vec<Rect>> = damage.map(|regions| regions.iter().map(logical).collect());
        let (width, height) = harness.window();
        let window = ((width as f32 / scale) as u32, (height as f32 / scale) as u32);
        let theme = harness.runtime().theme();
        let typography = theme
            .typography(&typography::MONO.into())
            .or_else(|_| theme.typography(&typography::BODY.into()))
            .ok()?;
        // Laid out in units of layout like the application, then enlarged with it.
        let made = harness
            .last_kept()
            .map(|(kept, nodes, commands)| Made { kept, nodes, commands });
        let list = overlay(
            &self.counters,
            made,
            damage.as_deref(),
            window,
            &typography,
            &harness.text_engine(),
        );
        Some(if scale.to_bits() == 1.0_f32.to_bits() {
            list
        } else {
            list.scaled(scale)
        })
    }
}
