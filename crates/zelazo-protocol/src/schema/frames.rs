use serde::{Deserialize, Serialize};
use zelazo_test::KeptFrame;

/// `frames`: the last frames that changed the picture, once keeping them is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FramesParams {
    /// Keep this many from now on; 0 lets them go. Without it nothing changes.
    pub keep: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FramesResult {
    /// How many are kept at most; 0 when keeping was never asked for.
    pub keep: usize,
    /// Oldest first.
    pub frames: Vec<KeptFrame>,
}
