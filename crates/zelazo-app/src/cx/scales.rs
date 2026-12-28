//! The spacing, the radii and the control sizes of the theme.

use zelazo_theme::{ControlSizes, Theme};

use super::ViewCx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl Space {
    pub const fn token_name(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    Sm,
    Md,
    Lg,
    Full,
}

impl Radius {
    pub const fn token_name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Full => "full",
        }
    }
}

impl ViewCx {
    /// Spacing in pixels; every validated theme defines all five, 0 only appears for a hand-built `Theme`.
    pub fn space(&self, space: Space) -> f32 {
        self.spaces.get(space as usize).copied().unwrap_or(0.0)
    }

    /// How large the stock controls are in this theme.
    pub fn controls(&self) -> ControlSizes {
        self.controls
    }

    /// The height of a box that holds a line of text and is `height` tall in the theme's own size of text: as much
    /// taller as a line of the user's larger text is. For rows and fields of a fixed height; what grows with its
    /// content needs none.
    pub fn line_box(&self, height: f32) -> f32 {
        height + self.theme().line_growth()
    }

    /// `size`, which stands beside text or holds a few letters across (a mark, a column of numbers), as much larger
    /// as the user's larger text.
    pub fn beside_text(&self, size: f32) -> f32 {
        self.theme().beside_text(size)
    }

    pub fn radius(&self, radius: Radius) -> f32 {
        self.radii.get(radius as usize).copied().unwrap_or(0.0)
    }
}

pub(super) fn scales(theme: &Theme) -> ([f32; 5], [f32; 4]) {
    let space = |space: Space| theme.space.get(space.token_name()).copied().unwrap_or(0.0);
    let radius = |radius: Radius| theme.radius.get(radius.token_name()).copied().unwrap_or(0.0);
    (
        [Space::Xs, Space::Sm, Space::Md, Space::Lg, Space::Xl].map(space),
        [Radius::Sm, Radius::Md, Radius::Lg, Radius::Full].map(radius),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_and_radii_come_from_the_theme() {
        let cx = ViewCx::default();
        assert_eq!(
            (cx.space(Space::Xs), cx.space(Space::Md), cx.space(Space::Xl)),
            (4.0, 12.0, 24.0)
        );
        assert_eq!(
            (cx.radius(Radius::Sm), cx.radius(Radius::Md), cx.radius(Radius::Full)),
            (4.0, 6.0, 9999.0)
        );
    }

    #[test]
    fn a_theme_without_a_token_gives_zero_instead_of_failing() {
        let mut theme = Theme::dark();
        theme.space.clear();
        assert_eq!(ViewCx::new(theme).space(Space::Md), 0.0);
    }
}
