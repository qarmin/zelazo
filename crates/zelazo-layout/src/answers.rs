//! What a measured node was asked and answered: when it shows something else and still answers the same, nothing
//! solved from its answers has to be solved again.

use taffy::{AvailableSpace, CompactLength, Dimension, LayoutInput, LengthPercentage, RunMode, Size, Style};

/// What a measured node is asked for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Asked {
    pub(crate) known: Size<Option<f32>>,
    pub(crate) space: Size<AvailableSpace>,
    /// The algorithm reads only the width of the answer.
    pub(crate) width_only: bool,
    /// The box is already settled at `space`: only how far the answer reaches beyond it is read.
    pub(crate) settled: bool,
}

/// More questions than this about one node are not kept: its answers then count as unknown.
const ANSWERS_KEPT: usize = 12;

/// Every question a measured node was asked since its cache was last emptied, with the answer: all that what is
/// cached of the node and above it knows of what the node shows.
#[derive(Default)]
pub(crate) struct Answers {
    given: Vec<(Asked, Size<f32>)>,
    /// More were given than are kept.
    more: bool,
}

impl Answers {
    pub(crate) fn note(&mut self, asked: Asked, answer: Size<f32>) {
        if self.more || self.given.iter().any(|(kept, _)| *kept == asked) {
            return;
        }
        if self.given.len() == ANSWERS_KEPT {
            self.clear();
            self.more = true;
        } else {
            let given = self.given.len();
            if given == self.given.capacity() {
                // Doubling would pass the most ever kept: a label asked a dozen questions holds 16 slots.
                self.given.reserve_exact((given * 2).clamp(4, ANSWERS_KEPT) - given);
            }
            self.given.push((asked, answer));
        }
    }

    pub(crate) fn clear(&mut self) {
        self.given.clear();
        self.more = false;
    }

    /// Every question kept gets from `measure` the answer it got, or one as far within `room` as that was; never
    /// so when some were not kept.
    pub(crate) fn as_before(&self, room: Size<Option<f32>>, mut measure: impl FnMut(Asked) -> Size<f32>) -> bool {
        !self.more
            && self
                .given
                .iter()
                .all(|(asked, answer)| same_size(measure(*asked), *answer, room))
    }
}

/// What a measured node answered in one solve, so a question asked again there is not measured again.
#[derive(Default)]
pub(crate) struct Recent {
    solve: u32,
    given: Vec<(Asked, Size<f32>)>,
}

impl Recent {
    pub(crate) fn recall(&mut self, solve: u32, asked: &Asked) -> Option<Size<f32>> {
        if self.solve != solve {
            self.solve = solve;
            self.given.clear();
            return None;
        }
        self.given
            .iter()
            .find_map(|(kept, answer)| (kept == asked).then_some(*answer))
    }

    pub(crate) fn note(&mut self, asked: Asked, answer: Size<f32>) {
        self.given.push((asked, answer));
    }

    pub(crate) fn forget(&mut self) {
        self.solve = 0;
        self.given.clear();
    }
}

fn same_size(a: Size<f32>, b: Size<f32>, room: Size<Option<f32>>) -> bool {
    let same = |a: f32, b: f32, room: Option<f32>| {
        a.to_bits() == b.to_bits() || room.is_some_and(|room| a <= room && b <= room)
    };
    same(a.width, b.width, room.width) && same(a.height, b.height, room.height)
}

/// Whether a leaf laid out with `inputs` has a box that does not come from its answer: it is placed, and its size
/// is known on both axes from the algorithm above it or from its own pixel size.
pub(crate) fn settled(inputs: &LayoutInput, style: &Style) -> bool {
    let fixed =
        |known: Option<f32>, size: Dimension| known.is_some() || size.into_raw().tag() == CompactLength::LENGTH_TAG;
    inputs.run_mode == RunMode::PerformLayout
        && fixed(inputs.known_dimensions.width, style.size.width)
        && fixed(inputs.known_dimensions.height, style.size.height)
}

/// The room inside the box of an absolutely placed node sized in pixels on an axis. Its size there never comes from
/// what it answers, which then only says how far it overflows: anything within the room is not at all. A node in a
/// flow is left out, as its answer is also its smallest size there.
pub(crate) fn fixed_room(style: &Style, solved: zelazo_ir::Size<f32>) -> Size<Option<f32>> {
    if !style.position.is_out_of_flow() {
        return Size::NONE;
    }
    let length = |raw: CompactLength| (raw.tag() == CompactLength::LENGTH_TAG).then(|| raw.value());
    let pad = |start: LengthPercentage, end: LengthPercentage| {
        length(start.into_raw())
            .zip(length(end.into_raw()))
            .map(|(start, end)| start + end)
    };
    let room = |size: Dimension, solved: f32, padding: Option<f32>| {
        length(size.into_raw()).and(padding).map(|padding| solved - padding)
    };
    Size {
        width: room(
            style.size.width,
            solved.width,
            pad(style.padding.left, style.padding.right),
        ),
        height: room(
            style.size.height,
            solved.height,
            pad(style.padding.top, style.padding.bottom),
        ),
    }
}
