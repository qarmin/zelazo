use serde::{Deserialize, Serialize};
use zelazo_test::{FRAME_BUDGET_US, SlowFrames};

/// `slow_frames`: what the frames cost since they were last counted anew, and why the slowest did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SlowFramesParams {
    /// Count from here on instead of answering what came before: ask so, do what is slow, then ask without it.
    pub anew: bool,
    /// What a frame may take from now on, in milliseconds; in a window a refresh of its display, elsewhere 16.7.
    pub budget_ms: Option<f64>,
}

impl SlowFramesParams {
    pub(crate) fn budget_us(self) -> Option<u64> {
        let micros = |ms: f64| {
            if ms.is_finite() && ms > 0.0 {
                (ms * 1000.0) as u64
            } else {
                FRAME_BUDGET_US
            }
        };
        self.budget_ms.map(micros)
    }
}

/// `lines` say the same as `frames.slowest`, to read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SlowFramesResult {
    pub lines: Vec<String>,
    #[serde(flatten)]
    pub found: SlowFrames,
}
