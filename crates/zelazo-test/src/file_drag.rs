use zelazo_app::{DragOutcome, FileDrag};

use crate::harness::HarnessCore;

impl HarnessCore {
    /// Ends the drag of files out of the window that the application started with `Task::start_file_drag` as the
    /// receiver would (`Dropped(action)`, or `Cancelled`) and applies the answer; returns what was dragged, `None`
    /// when no drag was waiting.
    pub fn finish_file_drag(&mut self, outcome: DragOutcome) -> Option<FileDrag> {
        let (drag, finish) = self.runtime.platform().take_file_drag()?;
        finish(outcome);
        self.pump_tasks();
        Some(drag)
    }
}
