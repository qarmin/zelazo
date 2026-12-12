//! The quads of a frame made from the quads of the frame before: a command that is still at its place keeps its
//! quads, one that changed into as many quads is written over them, and only where a count differs is the rest of
//! the list built again. What comes out is what `build` makes of the whole list.

use std::ops::Range;
use std::sync::Arc;

use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList};
use zelazo_text::SharedText;

use super::{AtlasFull, BuildStats, Built, Instance, Quads, Resources, build_one};

/// Where the quads of one command of the last frame are, and what it became.
#[derive(Clone, Copy)]
struct Slot {
    start: u32,
    count: u32,
    built: Built,
}

/// The quads that are not the ones the frame before had at their place.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Changed {
    All,
    /// In rising order, none overlapping; the last may end where the list ends now.
    Ranges(Vec<Range<u32>>),
}

/// Which command every quad of the last frame came from.
#[derive(Default)]
pub(crate) struct KeptQuads {
    /// Per slot, the command it was built from; `None` for one built again in every frame. Apart from the slots, so
    /// that a frame that kept most commands only runs along two arrays of pointers.
    commands: Vec<Option<Arc<Command>>>,
    slots: Vec<Slot>,
    /// What the slots add up to.
    totals: BuildStats,
    window: [u32; 4],
}

impl KeptQuads {
    /// Nothing is kept: the next frame is built whole.
    pub(crate) fn forget(&mut self) {
        self.truncate(0);
    }

    /// Nothing is kept: the next `update` builds every quad, looking up every glyph it draws.
    pub(crate) fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    fn end(&self) -> u32 {
        self.slots.last().map_or(0, |last| last.start + last.count)
    }

    fn truncate(&mut self, len: usize) {
        for slot in self.slots.drain(len.min(self.slots.len())..) {
            self.totals.remove(&slot.built);
        }
        self.commands.truncate(len);
    }

    /// How many commands from `place` on are the very commands kept at their place.
    fn kept_from(&self, place: usize, commands: &[Arc<Command>]) -> usize {
        let kept = self.commands.get(place..).unwrap_or_default();
        let commands = commands.get(place..).unwrap_or_default();
        kept.iter()
            .zip(commands)
            .take_while(|(kept, command)| kept.as_ref().is_some_and(|kept| Arc::ptr_eq(kept, command)))
            .count()
    }

    /// Brings `quads`, the quads of the last call, to the quads of `list`. After an error nothing is in a usable
    /// state: the caller forgets and builds again.
    pub(crate) fn update(
        &mut self,
        list: &DisplayList,
        window: Rect,
        text: &SharedText,
        resources: &mut impl Resources,
        quads: &mut Quads,
    ) -> Result<(BuildStats, Changed), AtlasFull> {
        let window_bits = [window.x, window.y, window.width, window.height].map(f32::to_bits);
        let whole = self.window != window_bits || quads.instances.len() != self.end() as usize;
        if whole {
            self.truncate(0);
            quads.instances.clear();
            self.window = window_bits;
        }
        quads.textured.clear();
        let commands = list.commands.as_slice();
        let mut ranges: Vec<Range<u32>> = Vec::new();
        let mut scratch: Vec<Instance> = Vec::new();
        // The quad from which everything is built anew, once a command has another number of quads.
        let mut rest_from: Option<u32> = None;
        let mut place = 0;
        loop {
            place += self.kept_from(place, commands);
            let Some(command) = commands.get(place) else {
                break;
            };
            // Past a command with another number of quads nothing is kept: the list of kept commands ends there.
            let Some(slot) = self.slots.get(place).copied() else {
                let start = u32::try_from(quads.instances.len()).unwrap_or(u32::MAX);
                rest_from.get_or_insert(start);
                self.truncate(place);
                let built = build_one(command, window, text, resources, &mut quads.instances)?;
                self.push(command, start, built, quads);
                place += 1;
                continue;
            };
            scratch.clear();
            let built = build_one(command, window, text, resources, &mut scratch)?;
            let (start, count) = (slot.start, slot.count);
            let slots = quads.instances.get_mut(start as usize..(start + count) as usize);
            let Some(slots) = slots.filter(|slots| slots.len() == scratch.len()) else {
                rest_from = Some(start);
                quads.instances.truncate(start as usize);
                quads.instances.extend_from_slice(&scratch);
                self.truncate(place);
                self.push(command, start, built, quads);
                place += 1;
                continue;
            };
            if *slots != *scratch {
                slots.copy_from_slice(&scratch);
                ranges.push(start..start + count);
            }
            if let Some(texture) = built.texture {
                quads.textured.push((start, texture));
            }
            self.totals.remove(&slot.built);
            self.totals.add(&built);
            if let (Some(kept), Some(slot)) = (self.commands.get_mut(place), self.slots.get_mut(place)) {
                *kept = (!built.volatile).then(|| Arc::clone(command));
                slot.built = built;
            }
            place += 1;
        }
        if rest_from.is_none() && self.slots.len() > commands.len() {
            self.truncate(commands.len());
            quads.instances.truncate(self.end() as usize);
        }
        if let Some(from) = rest_from {
            ranges.push(from..u32::try_from(quads.instances.len()).unwrap_or(u32::MAX));
        }
        let changed = if whole { Changed::All } else { Changed::Ranges(ranges) };
        Ok((self.totals, changed))
    }

    /// Notes the command whose quads are the last ones of `quads`, from `start` on.
    fn push(&mut self, command: &Arc<Command>, start: u32, built: Built, quads: &mut Quads) {
        if let Some(texture) = built.texture {
            quads.textured.push((start, texture));
        }
        let end = u32::try_from(quads.instances.len()).unwrap_or(u32::MAX);
        self.commands.push((!built.volatile).then(|| Arc::clone(command)));
        self.slots.push(Slot {
            start,
            count: end.saturating_sub(start),
            built,
        });
        self.totals.add(&built);
    }
}
