//! What a desktop identifies a window by: its icon, application id, starting position and minimum size.

use winit::{
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position, Size},
    window::{Icon, WindowAttributes},
};

/// A window icon in 8-bit RGBA, row after row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowIcon {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl WindowIcon {
    /// `None` when `rgba` is not `width * height * 4` bytes or the picture is empty.
    pub fn new(rgba: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        let pixels = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
        (pixels > 0 && rgba.len() == pixels.checked_mul(4)?).then_some(Self { rgba, width, height })
    }

    #[cfg(all(feature = "tray", not(any(target_os = "android", target_family = "wasm"))))]
    pub(crate) fn picture(&self) -> (&[u8], (u32, u32)) {
        (&self.rgba, (self.width, self.height))
    }

    fn to_winit(&self) -> Option<Icon> {
        Icon::from_rgba(self.rgba.clone(), self.width, self.height).ok()
    }
}

/// The parts of a window's attributes that are about the desktop, not about drawing.
#[derive(Clone, Copy)]
pub(crate) struct Identity<'a> {
    pub icon: Option<&'a WindowIcon>,
    pub app_id: Option<&'a str>,
    pub min_size: Option<(u32, u32)>,
    pub position: Option<(i32, i32)>,
    pub monitor: Option<MonitorPlace>,
    /// Sizes and positions are in pixels of the screen, not in units of layout.
    pub unscaled: bool,
}

/// Where a monitor's top left is on the desktop, in pixels, and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorPlace {
    pub origin: (i32, i32),
    pub scale: f64,
}

impl MonitorPlace {
    pub(crate) fn of(monitor: &winit::monitor::MonitorHandle) -> Self {
        let origin = monitor.position();
        Self {
            origin: (origin.x, origin.y),
            scale: monitor.scale_factor(),
        }
    }

    fn place(self, (x, y): (i32, i32), unscaled: bool) -> PhysicalPosition<i32> {
        let scale = if unscaled { 1.0 } else { self.scale };
        #[expect(clippy::cast_possible_truncation)]
        let moved = |offset: i32, origin: i32| origin.saturating_add((f64::from(offset) * scale).round() as i32);
        PhysicalPosition::new(moved(x, self.origin.0), moved(y, self.origin.1))
    }
}

impl Identity<'_> {
    pub(crate) fn apply(self, mut attributes: WindowAttributes) -> WindowAttributes {
        if let Some(icon) = self.icon.and_then(WindowIcon::to_winit) {
            #[cfg(windows)]
            {
                // Windows keeps a second icon for the taskbar and Alt+Tab, which winit sets apart.
                attributes = winit::platform::windows::WindowAttributesExtWindows::with_taskbar_icon(
                    attributes,
                    Some(icon.clone()),
                );
            }
            attributes = attributes.with_window_icon(Some(icon));
        }
        if let Some((width, height)) = self.min_size {
            let size: Size = if self.unscaled {
                PhysicalSize::new(width, height).into()
            } else {
                LogicalSize::new(width, height).into()
            };
            attributes = attributes.with_min_inner_size(size);
        }
        if let Some(monitor) = self.monitor {
            let position: Position = monitor.place(self.position.unwrap_or_default(), self.unscaled).into();
            attributes = attributes.with_position(position);
        } else if let Some((x, y)) = self.position {
            let position: Position = if self.unscaled {
                PhysicalPosition::new(x, y).into()
            } else {
                LogicalPosition::new(x, y).into()
            };
            attributes = attributes.with_position(position);
        }
        match self.app_id {
            Some(app_id) => named(attributes, app_id),
            None => attributes,
        }
    }
}

#[cfg(all(target_os = "linux", feature = "wayland"))]
fn wayland_named(attributes: WindowAttributes, app_id: &str) -> WindowAttributes {
    winit::platform::wayland::WindowAttributesExtWayland::with_name(attributes, app_id, app_id)
}

#[cfg(not(all(target_os = "linux", feature = "wayland")))]
fn wayland_named(attributes: WindowAttributes, _app_id: &str) -> WindowAttributes {
    attributes
}

#[cfg(all(target_os = "linux", feature = "x11"))]
fn x11_named(attributes: WindowAttributes, app_id: &str) -> WindowAttributes {
    winit::platform::x11::WindowAttributesExtX11::with_name(attributes, app_id, app_id)
}

#[cfg(not(all(target_os = "linux", feature = "x11")))]
fn x11_named(attributes: WindowAttributes, _app_id: &str) -> WindowAttributes {
    attributes
}

fn named(attributes: WindowAttributes, app_id: &str) -> WindowAttributes {
    x11_named(wayland_named(attributes, app_id), app_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_needs_four_bytes_a_pixel() {
        assert!(WindowIcon::new(vec![0; 16], 2, 2).is_some());
        assert!(WindowIcon::new(vec![0; 15], 2, 2).is_none());
        assert!(WindowIcon::new(Vec::new(), 0, 0).is_none());
    }

    #[test]
    fn the_attributes_take_what_the_identity_says() {
        let icon = WindowIcon::new(vec![255; 16], 2, 2).unwrap();
        let identity = Identity {
            icon: Some(&icon),
            app_id: Some("org.example.app"),
            min_size: Some((320, 200)),
            position: Some((10, 20)),
            monitor: None,
            unscaled: false,
        };
        let attributes = identity.apply(WindowAttributes::default());
        assert!(attributes.window_icon.is_some());
        assert_eq!(attributes.min_inner_size, Some(LogicalSize::new(320, 200).into()));
        assert_eq!(attributes.position, Some(LogicalPosition::new(10, 20).into()));
    }

    #[test]
    fn a_position_is_from_the_top_left_of_the_chosen_monitor() {
        let monitor = MonitorPlace {
            origin: (1920, -100),
            scale: 2.0,
        };
        assert_eq!(monitor.place((10, 20), false), PhysicalPosition::new(1940, -60));
        assert_eq!(monitor.place((10, 20), true), PhysicalPosition::new(1930, -80));
        assert_eq!(monitor.place((0, 0), false), PhysicalPosition::new(1920, -100));
    }
}
