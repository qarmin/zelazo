//! What reaches a node from above and changes how it paints: opacity, the nearest motion, and where it is drawn.

use std::sync::Arc;

use zelazo_ir::{Corner, Node, Overflow, Travel};
use zelazo_layout::{Layout, NodeLayout, Rect};
use zelazo_theme::{Motion, Theme};

use crate::{
    radii::Radii,
    transform::{Moved, Owner, Similarity},
    turn::Turn,
};

#[derive(Clone, Debug)]
pub(crate) struct Fade {
    /// The product of the node's own and its ancestors' opacity.
    pub(crate) opacity: f32,
    /// The node's own motion or the nearest one above.
    pub(crate) motion: Motion,
    /// Where the node is drawn: its own transform after every one above.
    pub(crate) transform: Similarity,
    /// While `transform` moves anything: the clip that holds the outermost moved node from outside, which stays.
    pub(crate) clip_above: Option<Option<Rect>>,
    pub(crate) moved: Option<Arc<Moved>>,
    /// The box and corners of the nearest clipping node above with round corners: the node's commands are cut there.
    pub(crate) round_clip: Option<(Rect, Radii)>,
    /// What the node's children are cut to: its own box and corners when it clips with round corners, else the same.
    pub(crate) round_below: Option<(Rect, Radii)>,
    /// The nearest turned node, the node itself included.
    pub(crate) turn: Option<Arc<Turn>>,
}

impl Default for Fade {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            motion: Motion::None,
            transform: Similarity::IDENTITY,
            clip_above: None,
            moved: None,
            round_clip: None,
            round_below: None,
            turn: None,
        }
    }
}

impl Fade {
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.opacity.to_bits() == other.opacity.to_bits()
            && self.motion == other.motion
            && self.transform.same(other.transform)
            && self.clip_above == other.clip_above
            && self.moved == other.moved
            && self.round_clip == other.round_clip
            && self.round_below == other.round_below
            && self.turn == other.turn
    }

    /// Where a command of the node may paint: the clips inside a moved subtree move with it.
    pub(crate) fn clip(&self, clip: Option<Rect>) -> Option<Rect> {
        moved(self.clip_above.as_ref(), self.transform, clip)
    }
}

fn moved(clip_above: Option<&Option<Rect>>, transform: Similarity, clip: Option<Rect>) -> Option<Rect> {
    match clip_above {
        Some(above) => crate::transform::moved_clip(clip, transform, *above),
        None => clip,
    }
}

/// Per node in tree order, what reaches it from above, its own included.
pub(crate) fn inherited_fades(sources: &[&Node], layout: &Layout, theme: &Theme) -> Vec<Fade> {
    let mut inherited: Vec<Fade> = Vec::with_capacity(sources.len());
    for (source, placed) in sources.iter().zip(layout.nodes()) {
        let fade = fade_under(
            placed.parent.and_then(|parent| inherited.get(parent)),
            source,
            placed,
            theme,
        );
        inherited.push(fade);
    }
    inherited
}

/// A node's opacity multiplied by what is above it, its own motion or the one above, and its transform after the
/// ones above; a node with a motion of its own joins the owners its subtree's commands carry to the animator.
pub(crate) fn fade_under(above: Option<&Fade>, source: &Node, placed: &NodeLayout, theme: &Theme) -> Fade {
    let none = Fade::default();
    let above = above.unwrap_or(&none);
    let effects = &source.style.effects;
    let own_opacity = effects
        .opacity
        .map_or(1.0, |percent| f32::from(percent.min(100)) / 100.0);
    let own_motion = effects
        .motion
        .as_ref()
        .and_then(|token| theme.optional_motion(token))
        .filter(|motion| *motion != Motion::None);
    let own = effects.transform.map_or(Similarity::IDENTITY, |transform| {
        Similarity::of_box(transform, placed.rect)
    });
    let transform = above.transform.then_after(own);
    let clip_above = match above.clip_above {
        Some(kept) => Some(kept),
        None => (!transform.is_identity()).then_some(placed.clip),
    };
    let owner = own_motion.map(|motion| Owner {
        key: placed.key.clone(),
        outer: above.transform,
        own,
        motion,
        clip_above: placed.clip,
        enter: effects.enter.map(|enter| Similarity::of_box(enter, placed.rect)),
        place: place_of(effects.travel, placed.rect),
    });
    let moved = Moved::under(above.moved.as_ref(), owner);
    let turn = if let Some(zelazo_ir::Px(angle)) = effects.transform.and_then(|transform| transform.angle) {
        let clip = crate::fade::moved(clip_above.as_ref(), transform, placed.clip);
        let turn = Turn::of_node(
            (&placed.key, angle),
            (placed.rect, transform),
            clip,
            (above.turn.as_ref(), moved.as_ref()),
        );
        Some(Arc::new(turn))
    } else {
        above.turn.clone()
    };
    Fade {
        turn,
        opacity: above.opacity * own_opacity,
        motion: own_motion.unwrap_or(above.motion),
        transform,
        clip_above,
        moved,
        round_clip: above.round_below,
        round_below: round_corners(source, placed, theme).or(above.round_below),
    }
}

/// Whether the node clips on both axes and names a radius: what cuts its children along round corners.
pub(crate) fn may_round(source: &Node) -> bool {
    let layout = &source.layout;
    layout.overflow_x != Overflow::Visible
        && layout.overflow_y != Overflow::Visible
        && (source.style.radius.is_some() || source.style.effects.corners.is_some())
}

/// The box and corners a node cuts its children to: one that clips on both axes and has round corners.
fn round_corners(source: &Node, placed: &NodeLayout, theme: &Theme) -> Option<(Rect, Radii)> {
    if !may_round(source) {
        return None;
    }
    let radius = source
        .style
        .radius
        .as_ref()
        .and_then(|token| theme.radius(token).ok())
        .unwrap_or(0.0);
    let radii = match source.style.effects.corners.as_ref() {
        None => Radii::all(radius),
        Some(corners) => Radii::new(corners.each().map(|corner| match corner {
            Corner::Radius => radius,
            Corner::Square => 0.0,
            Corner::Token(token) => theme.radius(token).unwrap_or(0.0),
        }))
        .fitted(placed.rect),
    };
    let half = placed.rect.width.min(placed.rect.height) / 2.0;
    (!radii.is_square()).then(|| (placed.rect, radii.map(|radius| radius.min(half))))
}

/// The corners of `clip` that lie on the corners of `round`, the box of a clipping node with round corners, rounded
/// as those; the others square. Exact where `clip` is that box or keeps away from its corners.
pub(crate) fn clip_corners(clip: Option<Rect>, round: Option<(Rect, Radii)>) -> Radii {
    let (Some(clip), Some((round, radii))) = (clip, round) else {
        return Radii::ZERO;
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let [top_left, top_right, bottom_right, bottom_left] = radii.array();
    let (left, top, right, bottom) = (
        near(clip.x, round.x),
        near(clip.y, round.y),
        near(clip.right(), round.right()),
        near(clip.bottom(), round.bottom()),
    );
    let on = |at: bool, radius: f32| if at { radius } else { 0.0 };
    Radii::new([
        on(left && top, top_left),
        on(right && top, top_right),
        on(right && bottom, bottom_right),
        on(left && bottom, bottom_left),
    ])
}

/// The box that a node on its way from one place to another is drawn from and to; one that glides has no size there, so
/// that nothing scales it and its corner alone counts.
fn place_of(travel: Travel, rect: Rect) -> Option<Rect> {
    match travel {
        Travel::Jumps => None,
        Travel::Grows => Some(rect),
        Travel::Glides => Some(Rect::new(rect.x, rect.y, 0.0, 0.0)),
    }
}
