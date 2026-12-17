use std::str::FromStr;

use crate::error::KmsError;

/// How the application's picture is turned on the panel, counter-clockwise as Wayland's `wl_output` transforms (and
/// weston's `transform=rotate-270`) count it: a landscape panel mounted upright shows a portrait application with
/// `Rotate90` or `Rotate270`. Touch and pointer positions are turned back the same way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rotation {
    #[default]
    None,
    Rotate90,
    Rotate180,
    Rotate270,
}

impl FromStr for Rotation {
    type Err = KmsError;

    fn from_str(text: &str) -> Result<Self, KmsError> {
        match text.trim().trim_start_matches("rotate-") {
            "0" | "normal" => Ok(Self::None),
            "90" => Ok(Self::Rotate90),
            "180" => Ok(Self::Rotate180),
            "270" => Ok(Self::Rotate270),
            _ => Err(KmsError::Rotation(text.to_owned())),
        }
    }
}

impl Rotation {
    /// Whether width and height swap between the panel and the application.
    pub fn swaps(self) -> bool {
        matches!(self, Self::Rotate90 | Self::Rotate270)
    }

    /// The application's size on a panel of `panel` pixels.
    pub fn app_size(self, panel: (u32, u32)) -> (u32, u32) {
        if self.swaps() { (panel.1, panel.0) } else { panel }
    }

    /// The panel pixel that shows the application's pixel `(x, y)`; `app` is the application's size.
    pub fn to_panel(self, app: (usize, usize), x: usize, y: usize) -> (usize, usize) {
        let (width, height) = app;
        match self {
            Self::None => (x, y),
            Self::Rotate90 => (y, width - 1 - x),
            Self::Rotate180 => (width - 1 - x, height - 1 - y),
            Self::Rotate270 => (height - 1 - y, x),
        }
    }

    /// The application's position of a point `(x, y)` on a panel of `panel` size.
    pub fn to_app(self, panel: (f32, f32), x: f32, y: f32) -> (f32, f32) {
        let (width, height) = panel;
        match self {
            Self::None => (x, y),
            Self::Rotate90 => (height - y, x),
            Self::Rotate180 => (width - x, height - y),
            Self::Rotate270 => (y, width - x),
        }
    }

    /// A movement `(dx, dy)` on the panel as the application sees it.
    pub fn delta_to_app(self, dx: f32, dy: f32) -> (f32, f32) {
        match self {
            Self::None => (dx, dy),
            Self::Rotate90 => (-dy, dx),
            Self::Rotate180 => (-dx, -dy),
            Self::Rotate270 => (dy, -dx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: (usize, usize) = (4, 6);

    #[test]
    fn every_rotation_maps_the_application_onto_the_whole_panel_and_input_back() {
        for rotation in [
            Rotation::None,
            Rotation::Rotate90,
            Rotation::Rotate180,
            Rotation::Rotate270,
        ] {
            let panel = if rotation.swaps() { (APP.1, APP.0) } else { APP };
            let mut seen = std::collections::HashSet::new();
            for y in 0..APP.1 {
                for x in 0..APP.0 {
                    let (px, py) = rotation.to_panel(APP, x, y);
                    assert!(px < panel.0 && py < panel.1, "{rotation:?} ({x}, {y}) -> ({px}, {py})");
                    seen.insert((px, py));
                    // The centre of the panel pixel comes back as the centre of the application's pixel.
                    let back = rotation.to_app((panel.0 as f32, panel.1 as f32), px as f32 + 0.5, py as f32 + 0.5);
                    assert_eq!(back, (x as f32 + 0.5, y as f32 + 0.5), "{rotation:?}");
                }
            }
            assert_eq!(seen.len(), APP.0 * APP.1);
        }
    }

    #[test]
    fn rotate_270_puts_the_top_of_the_application_on_the_right_of_the_panel_as_weston_does() {
        assert_eq!(Rotation::Rotate270.to_panel(APP, 0, 0), (APP.1 - 1, 0));
        assert_eq!(Rotation::Rotate270.to_panel(APP, APP.0 - 1, 0), (APP.1 - 1, APP.0 - 1));
    }

    #[test]
    fn a_movement_turns_with_the_position() {
        for rotation in [
            Rotation::None,
            Rotation::Rotate90,
            Rotation::Rotate180,
            Rotation::Rotate270,
        ] {
            let panel = (6.0, 4.0);
            let start = rotation.to_app(panel, 1.0, 1.0);
            let end = rotation.to_app(panel, 3.0, 2.0);
            assert_eq!(
                rotation.delta_to_app(2.0, 1.0),
                (end.0 - start.0, end.1 - start.1),
                "{rotation:?}"
            );
        }
    }

    #[test]
    fn rotations_parse_as_numbers_or_weston_names() {
        assert_eq!("rotate-270".parse::<Rotation>().unwrap(), Rotation::Rotate270);
        assert_eq!("90".parse::<Rotation>().unwrap(), Rotation::Rotate90);
        assert_eq!("normal".parse::<Rotation>().unwrap(), Rotation::None);
        "45".parse::<Rotation>().unwrap_err();
    }
}
