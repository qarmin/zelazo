use zelazo_layout::Rect;
use zelazo_scene::Radii;

/// The clip of the commands being drawn: a rectangle, and the rounded box of a clipping node with round corners the
/// picture is also cut to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Clip {
    rect: Option<Rect>,
    round: Option<(Rect, Radii)>,
}

impl Clip {
    pub(crate) fn new(rect: Option<Rect>, round: Option<(Rect, Radii)>) -> Self {
        Self {
            rect,
            round: round.filter(|(_, radii)| !radii.is_square()),
        }
    }

    pub(crate) fn rect(&self) -> Option<Rect> {
        self.rect
    }

    pub(crate) fn round(&self) -> Option<(Rect, Radii)> {
        self.round
    }
}
