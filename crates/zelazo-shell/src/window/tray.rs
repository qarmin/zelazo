use zelazo_app::{App, TrayPress};

use super::Handler;

impl<A: App> Handler<A> {
    /// Shows in the tray what the application says after the last update.
    pub(super) fn follow_tray(&mut self) {
        let updates = self.session.harness().runtime().updates();
        // Without a window there is no icon to fall back to yet.
        if self.gfx.is_none() || self.tray_seen == Some(updates) {
            return;
        }
        self.tray_seen = Some(updates);
        let wanted = self.session.harness_mut().tray();
        self.show_tray(wanted);
    }

    pub(super) fn tray_pressed(&mut self, press: &TrayPress) {
        if let Err(error) = self.session.harness_mut().press_tray(press) {
            log::debug!("tray: {error}");
        }
    }

    #[cfg(all(feature = "tray", not(any(target_os = "android", target_family = "wasm"))))]
    fn show_tray(&mut self, wanted: Option<zelazo_app::TraySpec>) {
        let Some(spec) = wanted else {
            self.tray = None;
            return;
        };
        let look = crate::tray::WindowLook {
            icon: self.options.icon.as_ref(),
            scale: self.gfx.as_ref().map_or(1.0, |gfx| gfx.window.scale_factor()),
        };
        let shown = match &mut self.tray {
            Some(tray) => tray.show(spec, &look),
            None => crate::tray::Tray::new(spec, &look, &self.proxy).map(|tray| self.tray = Some(tray)),
        };
        if let Err(error) = shown {
            log::warn!("the tray: {error}");
        }
    }

    #[cfg(not(all(feature = "tray", not(any(target_os = "android", target_family = "wasm")))))]
    fn show_tray(&mut self, wanted: Option<zelazo_app::TraySpec>) {
        let Some(zelazo_app::TraySpec { tooltip, .. }) = wanted else {
            return;
        };
        if !std::mem::replace(&mut self.tray_missing_told, true) {
            log::warn!("{tooltip:?} is not shown in the tray: turn on the feature `tray`");
        }
    }
}
