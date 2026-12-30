//! What the parts of the last frame looked like.

use std::{cell::OnceCell, collections::HashMap};

use zelazo_ir::NodeKey;

use crate::{
    list::DisplayList,
    op::{Command, Op, Part},
    paint::Paint,
};

/// The list of the last frame, asked for what a node looked like that had no motion then: given one, it is no new part
/// that appears. Its colors are gathered with the first question, as most frames ask nothing.
pub(crate) struct LastLook<'a> {
    list: Option<&'a DisplayList>,
    paints: OnceCell<HashMap<(&'a NodeKey, Part), Paint>>,
}

impl<'a> LastLook<'a> {
    pub(crate) fn new(list: Option<&'a DisplayList>) -> Self {
        Self {
            list,
            paints: OnceCell::new(),
        }
    }

    pub(crate) fn paint(&self, key: &NodeKey, part: Part) -> Option<Paint> {
        let list = self.list?;
        let paints = self.paints.get_or_init(|| {
            let mut paints = HashMap::with_capacity(list.commands.len());
            for command in &list.commands {
                gather(command, &mut paints);
            }
            paints
        });
        paints.get(&(key, part)).cloned()
    }
}

fn gather<'a>(command: &'a Command, paints: &mut HashMap<(&'a NodeKey, Part), Paint>) {
    if let Op::Turned { commands, .. } = &command.op {
        for nested in commands {
            gather(nested, paints);
        }
    } else if let Some(paint) = Paint::of(&command.op) {
        paints.entry((&command.key, command.part)).or_insert(paint);
    }
}
