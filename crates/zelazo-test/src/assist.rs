//! What an assistive technology asks of a node in place of a pointer: to open it, to bring it into sight, to turn a page.

use zelazo_app::EventData;
use zelazo_ir::EventKind;

use crate::{
    HarnessError, Selector, Side,
    cause::Reason,
    harness::HarnessCore,
    reveal::{REVEAL_ROUNDS, step_into_view},
};

impl HarnessCore {
    /// Opens or closes a node that says whether it is open (`State::expanded`): through [`zelazo_app::Element::on_expand`]
    /// where it listens for that, else by a press. Nothing happens to one that is so already.
    pub fn set_expanded(&mut self, selector: impl Into<Selector>, open: bool) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        self.runtime.sync_view();
        let expanded = self.runtime.node().find(&key).and_then(|node| node.state.expanded);
        match expanded {
            None => Err(HarnessError::NotExpandable(key)),
            Some(now) if now == open => Ok(()),
            Some(_) if self.handles(&key, EventKind::Expand) => {
                self.dirty.add(Reason::Pointer);
                self.dispatch(&key, &EventData::Expand).map(drop)
            }
            Some(_) => {
                self.scroll_into_view(key.clone())?;
                self.click(key).map(drop)
            }
        }
    }

    /// Scrolls every box around a node by the least that shows it, also boxes that do not follow the focus
    /// (`Element::reveals_focus`). The page under a popup or a dialog stays where it is.
    pub fn scroll_into_view(&mut self, selector: impl Into<Selector>) -> Result<(), HarnessError> {
        let key = self.resolve(selector)?;
        for _ in 0..REVEAL_ROUNDS {
            self.ensure_frame()?;
            let step = self.rendered.as_ref().and_then(|rendered| {
                let (root, ui) = (self.runtime.node(), self.runtime.ui());
                step_into_view(root, &rendered.layout, ui, &key)
            });
            let Some((scrolled, offset)) = step else {
                break;
            };
            self.ground(&scrolled);
            self.scroll_to(&scrolled, offset.x, offset.y)?;
        }
        Ok(())
    }

    /// Scrolls a node by the page towards `side`, as Page Up and Page Down do. Returns whether it moved: not at its end.
    pub fn scroll_page(&mut self, selector: impl Into<Selector>, side: Side) -> Result<bool, HarnessError> {
        let key = self.resolve(selector)?;
        self.turn_page(&key, side)
    }
}
