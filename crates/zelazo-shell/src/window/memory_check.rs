//! A window that compares every frame with one from scratch (`WindowOptions::check_memory`, `ZELAZO_CHECK_MEMORY=1`)
//! and says so in the log the first time each difference shows.

use std::collections::HashSet;

use zelazo_app::App;
use zelazo_ir::Code;
use zelazo_test::HarnessError;

use crate::{options::WindowOptions, session::Session};

const REPORTED: [Code; 4] = [
    Code::StaleMemory,
    Code::KeptViewChanged,
    Code::StaleMemo,
    Code::ViewNotRepeatable,
];

pub(super) struct MemoryCheck {
    reported: HashSet<String>,
}

impl MemoryCheck {
    pub(super) fn wanted(options: &WindowOptions) -> Option<Self> {
        let on = options.check_memory || std::env::var("ZELAZO_CHECK_MEMORY").as_deref() == Ok("1");
        on.then(|| Self {
            reported: HashSet::new(),
        })
    }

    pub(super) fn report<A: App>(&mut self, session: &mut Session<A>) -> Result<(), HarnessError> {
        let found = session.harness_mut().diagnostics()?;
        for stale in found.iter().filter(|found| REPORTED.contains(&found.code)) {
            if self.reported.insert(stale.message.clone()) {
                warn(&format!("{}: {}", stale.code, stale.message));
            }
        }
        Ok(())
    }
}

#[expect(
    clippy::print_stderr,
    reason = "without a logger what the window finds is reported to the terminal the application runs in"
)]
pub(super) fn warn(line: &str) {
    if log::max_level() == log::LevelFilter::Off {
        eprintln!("[zelazo] {line}");
    } else {
        log::warn!(target: "zelazo", "{line}");
    }
}
