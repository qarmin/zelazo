//! How far content that pans for the on-screen keyboard (`Element::pans_for_keyboard`) moves up so that the focused
//! node clears the keyboard, as Android's `adjustPan` moves the window.
use zelazo_app::UiStore;
use zelazo_ir::Layer;
use zelazo_layout::Layout;

/// Room left between the bottom of the focused node and the top of the keyboard.
const PAN_MARGIN: f32 = 8.0;
/// How many times one frame is built and laid out again for a new pan.
pub(crate) const PAN_ROUNDS: usize = 2;

/// The pan for `layout`, laid out with the pan the store has: the focused node is assumed to move with it, and the
/// pan never exceeds the keyboard's height and the margin, so content that does not move cannot run away.
pub(crate) fn keyboard_pan(layout: &Layout, ui: &UiStore, window_height: f32) -> f32 {
    let keyboard_top = layout
        .paint_order()
        .filter(|placed| placed.layer == Layer::Keyboard)
        .map(|placed| placed.rect.y)
        .reduce(f32::min);
    let focused = ui.focus.as_ref().and_then(|key| layout.get(key));
    let (Some(top), Some(focused)) = (keyboard_top, focused) else {
        return 0.0;
    };
    if focused.layer == Layer::Keyboard {
        return ui.keyboard_pan;
    }
    let needed = ui.keyboard_pan + focused.rect.y + focused.rect.height + PAN_MARGIN - top;
    needed.clamp(0.0, (window_height - top + PAN_MARGIN).max(0.0))
}

impl crate::harness::HarnessCore {
    /// Whether a press at `point` lands on an on-screen keyboard, which is outside nothing (Qt `InputPanel`).
    pub(crate) fn lands_on_keyboard(
        &mut self,
        point: Option<zelazo_layout::Point>,
    ) -> Result<bool, crate::HarnessError> {
        let Some(point) = point else {
            return Ok(false);
        };
        self.ensure_frame()?;
        Ok(self
            .hit_layout()
            .and_then(|layout| layout.hit_chain(point).first().map(|top| top.layer == Layer::Keyboard))
            .unwrap_or(false))
    }
}
