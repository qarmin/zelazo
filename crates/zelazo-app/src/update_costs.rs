//! What the application's `update` cost: it runs on the window's thread, which draws and answers nothing meanwhile.

use serde::{Deserialize, Serialize};
use web_time::Instant;

use crate::log::Source;

/// One call of `update`, with the effects it asked for that run at once (the clipboard).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateCost {
    /// The message's variant without what it carries: `Save`, `Editor.Typed`.
    pub message: String,
    pub source: Source,
    pub us: u64,
}

/// One call of `update` for whoever writes a session down (`Runtime::record_updates`).
#[derive(Clone, Debug)]
pub struct UpdateRecord {
    pub began: Instant,
    /// As in `UpdateCost`.
    pub message: String,
    /// The start of the whole message as `Debug` shows it, with what it carries.
    pub shown: String,
    pub source: Source,
    pub us: u64,
}

/// The updates since this was last asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateCosts {
    pub count: u64,
    pub total_us: u64,
    pub slowest: Option<UpdateCost>,
}

impl UpdateCosts {
    /// These and then `later`.
    pub fn then(&mut self, later: Self) {
        self.count += later.count;
        self.total_us = self.total_us.saturating_add(later.total_us);
        let us = |cost: &Option<UpdateCost>| cost.as_ref().map(|cost| cost.us);
        if us(&later.slowest) > us(&self.slowest) {
            self.slowest = later.slowest;
        }
    }

    pub(crate) fn add(&mut self, us: u64, message: &str, source: &Source) {
        self.count += 1;
        self.total_us = self.total_us.saturating_add(us);
        if self.slowest.as_ref().is_none_or(|slowest| us > slowest.us) {
            self.slowest = Some(UpdateCost {
                message: message.to_owned(),
                source: source.clone(),
                us,
            });
        }
    }
}
