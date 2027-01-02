//! A paste whose text comes late: the program that has it is busy or hangs, and the window does not wait for it.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel},
    time::{Duration, Instant},
};

use zelazo_app::Reading;
use zelazo_ir::{NodeKey, WindowId};

use crate::{HarnessError, harness::HarnessCore};

/// How long a key waits for the text: programs answer within a few milliseconds, and a paste that is there before the
/// next key goes in before what that key types.
const PATIENCE: Duration = Duration::from_millis(100);
/// A text that comes later than this is not pasted: nobody expects it any more.
const LATEST: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(crate) struct LatePaste {
    window: WindowId,
    field: NodeKey,
    text: Receiver<Option<String>>,
    asked: Instant,
}

impl HarnessCore {
    /// The text for the field `key` when it is there soon; else it is pasted there when it comes, unless the focus went
    /// elsewhere or another paste was asked for meanwhile.
    pub(crate) fn read_soon(&mut self, reading: Reading<Option<String>>, key: &NodeKey) -> Option<String> {
        self.late_paste = None;
        let read = match reading {
            Reading::Ready(text) => return text.filter(|text| !text.is_empty()),
            Reading::Later(read) => read,
        };
        let (sender, text) = channel();
        let wake = self.runtime.waker();
        let started = std::thread::Builder::new()
            .name("zelazo-paste".to_owned())
            .spawn(move || {
                if sender.send(read()).is_ok() {
                    wake();
                }
            });
        // A system out of threads pastes nothing.
        started.ok()?;
        match text.recv_timeout(PATIENCE) {
            Ok(text) => text.filter(|text| !text.is_empty()),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                self.late_paste = Some(LatePaste {
                    window: self.pane_id,
                    field: key.clone(),
                    text,
                    asked: Instant::now(),
                });
                None
            }
        }
    }

    /// Pastes the text that came meanwhile.
    pub(crate) fn paste_late(&mut self) -> Result<(), HarnessError> {
        let Some(late) = self.late_paste.take() else {
            return Ok(());
        };
        let text = match late.text.try_recv() {
            Ok(text) => text.filter(|text| !text.is_empty()),
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => {
                self.late_paste = Some(late);
                return Ok(());
            }
        };
        let Some(text) = text.filter(|_| late.asked.elapsed() < LATEST) else {
            return Ok(());
        };
        let active = self.pane_id;
        if !self.select_window(late.window) {
            return Ok(());
        }
        let pasted = if self.runtime.ui().focus.as_ref() == Some(&late.field) {
            self.dirty.add(crate::cause::Reason::Keyboard);
            self.paste(&late.field, text).map(drop)
        } else {
            Ok(())
        };
        self.select_window(active);
        pasted
    }
}
