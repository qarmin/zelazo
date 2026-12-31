//! The keys on the title of a column (`Role::ColumnHeader`) that has the focus: the arrows walk the titles of the table,
//! Down goes to its rows, and Enter or Space presses it.

use zelazo_app::{Key, Modifiers};
use zelazo_behavior::{is_focusable, titles_beside};
use zelazo_ir::{NodeKey, Role};

use crate::{
    harness::HarnessCore,
    list_keys::{Step, step_among},
};

impl HarnessCore {
    pub(crate) fn is_on_title(&self) -> bool {
        self.focused_role() == Some(Role::ColumnHeader)
    }

    /// Whether the focused title keeps this key from the table around it, whose rows or cells would go somewhere by it.
    pub(crate) fn title_takes(&self, key: Key, modifiers: Modifiers) -> bool {
        let walks = matches!(key, Key::Left | Key::Right | Key::Home | Key::End | Key::Down);
        walks && modifiers == Modifiers::NONE && self.is_on_title()
    }

    /// The title `step` leads to from the title `from`.
    pub(crate) fn title_beside(&self, from: &NodeKey, step: Step) -> Option<NodeKey> {
        let (_, titles) = titles_beside(self.runtime.node(), from)?;
        let at = titles.iter().position(|title| title.key == *from)?;
        step_among(&titles, at, step, |_| true).map(|title| title.key.clone())
    }

    /// The table the focused title is of, for its rows to have the keys.
    pub(crate) fn table_under_title(&self) -> Option<NodeKey> {
        let focus = self.runtime.ui().focus.as_ref()?;
        let (table, _) = titles_beside(self.runtime.node(), focus)?;
        is_focusable(table).then(|| table.key.clone())
    }
}
