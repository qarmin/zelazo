//! Whether a list has a turning line, a command whose owners move or a backdrop, kept along with the list of the frame before:
//! a frame after a small change reads only the commands that are not that list's at their place.

use std::sync::Arc;

use crate::{
    list::DisplayList,
    op::{Command, Op},
    shared::next_unshared,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Traits {
    pub(crate) turns: bool,
    pub(crate) moved: bool,
    pub(crate) blurs: bool,
    /// A turned layer (`Op::Turned`).
    pub(crate) layers: bool,
}

impl Traits {
    fn of(command: &Command) -> Self {
        Self {
            turns: crate::spin::turns(command),
            moved: command.moved.is_some(),
            blurs: matches!(command.op, Op::Backdrop { .. }),
            layers: matches!(command.op, Op::Turned { .. }),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Watch {
    commands: Vec<Arc<Command>>,
    traits: Vec<Traits>,
    turning: usize,
    moving: usize,
    blurring: usize,
    layering: usize,
}

impl Watch {
    /// The traits of `list` as a whole: whether any of its commands has each.
    pub(crate) fn note(&mut self, list: &DisplayList) -> Traits {
        let len = list.commands.len();
        for gone in self.traits.split_off(len.min(self.traits.len())) {
            self.count(gone, false);
        }
        self.commands.truncate(len);
        let mut index = next_unshared(&self.commands, &list.commands, 0);
        while let (Some(seen), Some(command)) = (self.commands.get_mut(index), list.commands.get(index)) {
            *seen = Arc::clone(command);
            let (before, after) = (self.traits.get(index).copied().unwrap_or_default(), Traits::of(command));
            self.count(before, false);
            self.count(after, true);
            if let Some(traits) = self.traits.get_mut(index) {
                *traits = after;
            }
            index = next_unshared(&self.commands, &list.commands, index + 1);
        }
        for command in list.commands.get(self.commands.len()..).unwrap_or_default() {
            let traits = Traits::of(command);
            self.count(traits, true);
            self.traits.push(traits);
            self.commands.push(Arc::clone(command));
        }
        Traits {
            turns: self.turning > 0,
            moved: self.moving > 0,
            blurs: self.blurring > 0,
            layers: self.layering > 0,
        }
    }

    fn count(&mut self, traits: Traits, added: bool) {
        let step = |count: &mut usize, has: bool| match (has, added) {
            (false, _) => {}
            (true, true) => *count += 1,
            (true, false) => *count = count.saturating_sub(1),
        };
        step(&mut self.turning, traits.turns);
        step(&mut self.moving, traits.moved);
        step(&mut self.blurring, traits.blurs);
        step(&mut self.layering, traits.layers);
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{LineCap, NodeKey, Spin};
    use zelazo_layout::Rect;
    use zelazo_theme::Color;

    use super::*;
    use crate::{
        op::{Part, Turning},
        radii::Radii,
        transform::Moved,
    };

    fn command(index: usize, kind: u32) -> Arc<Command> {
        let key = NodeKey::new(format!("c{index}"));
        let op = if kind == 1 {
            Op::Polyline {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                points: vec![[0.0, 0.0], [4.0, 4.0]],
                width: 1.0,
                closed: false,
                breaks: Vec::new(),
                cap: LineCap::Round,
                dash: None,
                color: Color::rgb(0, 0, 0),
                turning: Some(Turning {
                    center: [2.0, 2.0],
                    width: 4.0,
                    spin: Spin::new(1000, 8),
                }),
            }
        } else if kind == 3 {
            Op::Backdrop {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                radii: Radii::ZERO,
                blur: 2.0,
                tint: Color::rgb(255, 255, 255),
            }
        } else {
            Op::Fill {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                radii: Radii::ZERO,
                color: Color::rgb(1, 2, 3),
            }
        };
        let mut command = Command::new(key, Part::Content, None, op);
        if kind == 2 {
            command.moved = Some(Arc::new(Moved { owners: Vec::new() }));
        }
        Arc::new(command)
    }

    #[test]
    fn the_traits_kept_across_frames_are_those_of_reading_the_whole_list() {
        let mut seed = 0x6d2b_79f5_u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut watch = Watch::default();
        let mut list = DisplayList::default();
        for _ in 0..400 {
            let rarity = [1, 3, 30][(next() % 3) as usize];
            for (index, slot) in list.commands.iter_mut().enumerate() {
                if next() % rarity == 0 {
                    *slot = command(index, next() % 12);
                }
            }
            match next() % 4 {
                0 => list.commands.truncate((next() % 50) as usize),
                1 => list
                    .commands
                    .extend((0..next() % 30).map(|index| command(index as usize, next() % 12))),
                _ => {}
            }
            let whole = list.commands.iter().fold(Traits::default(), |all, command| {
                let traits = Traits::of(command);
                Traits {
                    turns: all.turns | traits.turns,
                    moved: all.moved | traits.moved,
                    blurs: all.blurs | traits.blurs,
                    layers: all.layers | traits.layers,
                }
            });
            assert_eq!(watch.note(&list), whole);
        }
    }
}
