//! What a command is painted with, as the animator moves it: one color, or the stops of a gradient.

use zelazo_theme::Color;

use crate::op::Op;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Paint {
    One(Color),
    Stops(Vec<Color>),
}

impl Paint {
    /// `None` for an operation without a color of its own.
    pub(crate) fn of(op: &Op) -> Option<Self> {
        match op {
            Op::Fill { color, .. }
            | Op::Stroke { color, .. }
            | Op::Text { color, .. }
            | Op::Polygon { color, .. }
            | Op::Polyline { color, .. }
            | Op::Image { tint: color, .. }
            | Op::Video { tint: color, .. }
            | Op::Canvas { tint: color, .. }
            | Op::Backdrop { tint: color, .. } => Some(Self::One(*color)),
            Op::Shadow { shadow, .. } => Some(Self::One(shadow.color)),
            Op::Gradient { stops, .. } => Some(Self::Stops(stops.clone())),
            Op::Turned { .. } => None,
        }
    }

    /// The same colors seen through: where something fades in from and out to.
    pub(crate) fn clear(&self) -> Self {
        let clear = |color: &Color| Color { a: 0, ..*color };
        match self {
            Self::One(color) => Self::One(clear(color)),
            Self::Stops(stops) => Self::Stops(stops.iter().map(clear).collect()),
        }
    }

    /// `amount` of the way from this paint to `to`. A plain color spreads over the stops of a gradient; paints that
    /// have no stop for each other change at once.
    pub(crate) fn mix(&self, to: &Self, amount: f32) -> Self {
        match (self, to) {
            (Self::One(from), Self::One(to)) => Self::One(mix(*from, *to, amount)),
            (Self::One(from), Self::Stops(to)) => Self::Stops(to.iter().map(|to| mix(*from, *to, amount)).collect()),
            (Self::Stops(from), Self::Stops(to)) if from.len() == to.len() => {
                Self::Stops(from.iter().zip(to).map(|(from, to)| mix(*from, *to, amount)).collect())
            }
            (Self::Stops(_), _) => to.clone(),
        }
    }
}

/// The one color of `op`, to change it.
pub(crate) fn color_of(op: &mut Op) -> Option<&mut Color> {
    match op {
        Op::Fill { color, .. }
        | Op::Stroke { color, .. }
        | Op::Text { color, .. }
        | Op::Polygon { color, .. }
        | Op::Polyline { color, .. }
        | Op::Image { tint: color, .. }
        | Op::Video { tint: color, .. }
        | Op::Canvas { tint: color, .. }
        | Op::Backdrop { tint: color, .. } => Some(color),
        Op::Shadow { shadow, .. } => Some(&mut shadow.color),
        Op::Gradient { .. } | Op::Turned { .. } => None,
    }
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    let channel = |a: u8, b: u8| {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a: channel(from.a, to.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color::rgb(200, 0, 0);
    const BLUE: Color = Color::rgb(0, 0, 200);

    #[test]
    fn a_gradient_moves_stop_by_stop_and_a_plain_color_spreads_over_its_stops() {
        let (there, back) = (Paint::Stops(vec![RED, BLUE]), Paint::Stops(vec![BLUE, RED]));
        let purple = Color::rgb(100, 0, 100);
        assert_eq!(there.mix(&back, 0.5), Paint::Stops(vec![purple, purple]));
        assert_eq!(Paint::One(RED).mix(&there, 0.5), Paint::Stops(vec![RED, purple]));
    }

    #[test]
    fn paints_without_a_stop_for_each_other_change_at_once() {
        let (two, three) = (Paint::Stops(vec![RED, BLUE]), Paint::Stops(vec![RED, BLUE, RED]));
        assert_eq!(two.mix(&three, 0.1), three);
        assert_eq!(two.mix(&Paint::One(BLUE), 0.1), Paint::One(BLUE));
    }
}
