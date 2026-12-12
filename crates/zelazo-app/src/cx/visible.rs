use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::PoisonError;

use zelazo_ir::NodeKey;

use super::ViewCx;

impl ViewCx {
    /// Tells the runtime which rows of the virtual list `key` the view being built shows; the runtime hands a change
    /// to the list's `on_visible` handler.
    pub fn report_visible(&self, key: &str, rows: Range<usize>) {
        self.visible
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(NodeKey::new(key), rows);
    }

    pub(crate) fn take_visible(&self) -> BTreeMap<NodeKey, Range<usize>> {
        std::mem::take(&mut *self.visible.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
