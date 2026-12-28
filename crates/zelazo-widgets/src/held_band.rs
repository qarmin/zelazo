//! The rubber band of a selection while it is dragged over the items of a list, a grid or a table.

use std::ops::Range;

use zelazo_app::{DragMove, ScrollOffset, ViewCx};
use zelazo_behavior::{MultiSelection, SelectStep};

use crate::selection_band::Band;

/// `band` while the button that draws it over the list `key` is down. A list that was disabled or gone when it came up
/// heard nothing of that, so its state still has the band.
pub(crate) fn held<'a>(cx: &ViewCx, key: &str, band: Option<&'a Band>) -> Option<&'a Band> {
    band.filter(|_| cx.is_pressed(key))
}

/// A band and the selection it began with, which a band given up brings back.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BandHold(Option<HeldBand>);

#[derive(Clone, Debug, PartialEq)]
struct HeldBand {
    band: Band,
    before: MultiSelection,
}

/// Where a band was dragged to, in the box it is dragged over, and whether the button came up there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BandStep {
    pub drag: DragMove,
    pub scroll: ScrollOffset,
    pub ended: bool,
}

impl BandHold {
    pub(crate) fn band(&self) -> Option<&Band> {
        self.0.as_ref().map(|held| &held.band)
    }

    pub(crate) fn begin(&mut self, step: BandStep, chosen: &MultiSelection) {
        self.0 = Some(HeldBand {
            band: Band::started(step.drag, step.scroll),
            before: chosen.clone(),
        });
    }

    /// Selects in `chosen` the items `under` the band now.
    pub(crate) fn follow(
        &mut self,
        step: BandStep,
        chosen: &mut MultiSelection,
        under: impl Fn(&Band) -> Vec<Range<usize>>,
    ) {
        let Some(held) = &mut self.0 else { return };
        held.band.moved(step.drag, step.scroll);
        chosen.clone_from(&held.before);
        if !held.band.additive {
            chosen.apply(SelectStep::Nothing);
        }
        for items in under(&held.band) {
            chosen.add(items);
        }
        if step.ended {
            self.0 = None;
        }
    }

    /// The band is gone and the selection as before it.
    pub(crate) fn give_up(&mut self, chosen: &mut MultiSelection) {
        if let Some(held) = self.0.take() {
            *chosen = held.before;
        }
    }

    pub(crate) fn forget(&mut self) {
        self.0 = None;
    }
}
