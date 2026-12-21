//! What the system covers at the edges of the window (Android's status and navigation bars): the application learns it
//! as `ViewCx::safe_area` and pads its content. Nothing is covered on a desktop.

use zelazo_app::App;

use super::Handler;

impl<A: App> Handler<A> {
    /// Asks Android which edges it covers; winit 0.30 sends no event when that changes without a resize, so the loop
    /// asks before it waits.
    #[cfg(target_os = "android")]
    pub(super) fn update_safe_area(&mut self) {
        if jni_high::AndroidContext::get().is_none() {
            return;
        }
        let insets = match jni_high::android::insets::insets() {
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

    /// The system draws its icons dark on a light theme and light on a dark one; asked again only when that changes.
    #[cfg(target_os = "android")]
    pub(super) fn update_system_bars(&mut self) {
        if jni_high::AndroidContext::get().is_none() {
            return;
        }
        let light = self.session.harness_mut().runtime_mut().theme().scheme == zelazo_theme::Scheme::Light;
        if self.system_bars_light == Some(light) {
            return;
        }
        self.system_bars_light = Some(light);
        if let Err(error) = jni_high::android::system_bars::set_light_async(light) {
            log::warn!("system bars: {error}");
        }
    }

    #[cfg(not(target_os = "android"))]
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "the same signature on every platform"
    )]
    pub(super) fn update_safe_area(&mut self) {}

    #[cfg(not(target_os = "android"))]
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "the same signature on every platform"
    )]
    pub(super) fn update_system_bars(&mut self) {}
}
