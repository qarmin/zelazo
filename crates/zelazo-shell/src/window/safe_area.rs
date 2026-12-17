//! What the system covers at the edges of the window (Android's status and navigation bars): the application learns it
//! as `ViewCx::safe_area` and pads its content. Nothing is covered on a desktop.

use zelazo_app::App;

use super::Handler;

impl<A: App> Handler<A> {
    /// Asks Android which edges it covers; winit 0.30 sends no event when that changes without a resize, so the loop
    /// asks before it waits.
    #[cfg(target_os = "android")]
    pub(super) fn update_safe_area(&mut self) {
        let Some(android) = zelazo_android::Android::current() else {
            return;
        };
        let insets = match android.insets() {
            Ok(insets) => insets,
            Err(error) => {
                log::warn!("insets: {error}");
                return;
            }
        };
        let area = zelazo_ir::Edges {
            top: insets.top as f32,
            right: insets.right as f32,
            bottom: insets.bottom as f32,
            left: insets.left as f32,
        };
        if self.safe_area != area {
            self.safe_area = area;
            self.session.harness_mut().set_safe_area(area);
            self.stale = true;
        }
    }

    #[cfg(not(target_os = "android"))]
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "the same signature on every platform"
    )]
    pub(super) fn update_safe_area(&mut self) {}
}
