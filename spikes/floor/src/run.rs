use spike_common::{Args, FrameRing, Recorder, Scenario, StreamHandle};
use std::sync::Arc;

pub fn parse_args() -> Args {
    match Args::from_env() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    }
}

pub fn unsupported(what: &str) -> ! {
    eprintln!("floor: {what} is not implemented by this floor binary");
    std::process::exit(3);
}

pub fn scenario_name(s: Scenario) -> &'static str {
    match s {
        Scenario::Idle => "idle",
        Scenario::Video => "video",
        Scenario::List => "list",
        Scenario::Editor => "editor",
        Scenario::Widgets => "widgets",
        Scenario::Ui => "ui",
    }
}

pub struct Streams {
    pub ring: Arc<FrameRing>,
    pub handles: Vec<StreamHandle>,
    pub last_seq: Vec<u64>,
}

impl Streams {
    pub fn new(args: &Args) -> Self {
        let ring = FrameRing::generate(args.width, args.height);
        let handles = (0..args.streams).map(|i| StreamHandle::spawn(ring.clone(), args.fps, i)).collect();
        Self { ring, handles, last_seq: vec![0; args.streams] }
    }

    /// Index into the ring of the frame handed out by the stream.
    pub fn ring_index(&self, frame: &Arc<[u8]>) -> usize {
        self.ring.frames.iter().position(|f| Arc::ptr_eq(f, frame)).expect("frame comes from the ring")
    }

    pub fn produced(&self) -> Vec<u64> {
        self.handles.iter().map(StreamHandle::produced).collect()
    }
}

pub fn finish(rec: &Recorder, args: &Args, produced: &[u64]) {
    if let Some(out) = &args.out {
        if let Err(e) = rec.write(out, produced) {
            eprintln!("cannot write {}: {e}", out.display());
            std::process::exit(1);
        }
    } else {
        println!("{}", rec.finish_json(produced));
    }
}

pub struct Mean {
    pub sum: f64,
    pub n: u64,
}

impl Mean {
    pub const fn new() -> Self {
        Self { sum: 0.0, n: 0 }
    }
    pub fn add(&mut self, v: f64) {
        self.sum += v;
        self.n += 1;
    }
    pub fn mean(&self) -> f64 {
        if self.n == 0 { 0.0 } else { self.sum / self.n as f64 }
    }
}
