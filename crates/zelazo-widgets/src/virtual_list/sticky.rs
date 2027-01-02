//! Headers that stay at the top of a list while the rows of their group go by.

use zelazo_app::Element;
use zelazo_ir::{BORDER_WIDTH, Travel, tokens::color};

use super::{VirtualList, placed};
use crate::{
    rows::RowBlock,
    sticky_rows::{Pinned, StickyRows},
    style::token,
};

impl VirtualList<'_> {
    /// The rows that are the titles of those after them, up to the next title: the one whose group is at the top of the
    /// list stays there until the next one pushes it out, as in the lists of contacts of a phone. It is the same row with
    /// the same node, so what is in it can be pressed there; on a list of many selected rows it is one of them. Rows
    /// the list is asked to show come into sight under it.
    ///
    /// Groups with rows of another height than their titles take `row_heights` too. Rows that change their place glide,
    /// titles do not.
    #[must_use]
    pub fn sticky_rows(mut self, rows: &StickyRows) -> Self {
        self.sticky = Some(rows.clone());
        self
    }

    pub(super) fn pinned(&self) -> Option<Pinned> {
        let sticky = self.sticky.as_ref()?;
        let pinned = sticky.pinned(self.view().0, |row| self.row_top(row))?;
        (pinned.row < self.count).then_some(pinned)
    }

    /// How much of the top of the list the title of row `row` takes when the row is the first one under it.
    pub(super) fn header_height(&self, row: usize) -> f64 {
        let header = self.sticky.as_ref().and_then(|sticky| sticky.above(row));
        header.map_or(0.0, |header| self.row_top(header + 1) - self.row_top(header))
    }

    /// How far down the list, its border included, the title of row `row` reaches while it stays at the top.
    pub(super) fn covered_above(&self, row: usize) -> u16 {
        let height = self.header_height(row);
        if height > 0.0 {
            (height + f64::from(BORDER_WIDTH)).ceil() as u16
        } else {
            0
        }
    }

    pub(super) fn held_at_top<Msg: 'static>(
        (slot, content): (Element<Msg>, Element<Msg>),
        pinned: Pinned,
        block: &RowBlock,
    ) -> Element<Msg> {
        let slot = slot.map_node(|mut node| {
            node.style.fill.get_or_insert_with(|| token(color::SURFACE));
            node
        });
        placed((slot, content), block.place(pinned.top), pinned.height as f32)
    }

    pub(super) fn is_sticky(&self, row: usize) -> bool {
        self.sticky.as_ref().is_some_and(|sticky| sticky.contains(row))
    }

    /// A title goes along with the offset, which is no change of its place to slide through.
    pub(super) fn without_travel<Msg: 'static>(slot: Element<Msg>) -> Element<Msg> {
        slot.map_node(|mut node| {
            node.style.effects.travel = Travel::default();
            node.style.effects.motion = None;
            node
        })
    }
}
