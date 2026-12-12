use std::time::Duration;

/// What the producer of a stream says about its own work ([`crate::FrameSource::report`]), shown beside the stream in
/// a window's `stats`, so whoever looks into a slow or blank video sees the decoder's side of it too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProducerReport {
    /// What makes the frames and how, in the producer's words (`"imagia on the CPU"`).
    pub name: String,
    /// Inputs that reached the producer: camera frames, packets.
    pub received: u64,
    /// Frames made of them.
    pub made: u64,
    /// Inputs let go without a frame: a newer one came first, or nobody was looking.
    pub skipped: u64,
    /// Inputs no frame could be made of.
    pub failed: u64,
    /// Average time to make one frame.
    pub frame_time: Duration,
    /// Why the last failure failed.
    pub last_error: Option<String>,
}
