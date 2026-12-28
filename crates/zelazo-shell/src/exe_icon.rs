//! A window without an icon of its own shows the one in the executable (`zelazo-build`): Explorer finds that by itself,
//! a window has to be told.

use winit::{
    dpi::PhysicalSize,
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Icon, Window},
};

/// `zelazo_build::ICON_RESOURCE_ID`.
pub(crate) const ICON_RESOURCE_ID: u16 = 1;
/// The title bar's icon and the one of the taskbar and Alt+Tab, at 100%.
const SMALL_SIDE: f64 = 16.0;
const BIG_SIDE: f64 = 32.0;

/// Takes the picture drawn for this scale instead of letting the system stretch another; an executable without an icon leaves
/// the window as it was.
pub(crate) fn show(window: &Window, scale: f64) {
    let icon = |side: f64| {
        let side = (side * scale).round() as u32;
        Icon::from_resource(ICON_RESOURCE_ID, Some(PhysicalSize::new(side, side))).ok()
    };
    if let (Some(small), Some(big)) = (icon(SMALL_SIDE), icon(BIG_SIDE)) {
        window.set_window_icon(Some(small));
        window.set_taskbar_icon(Some(big));
    }
}
