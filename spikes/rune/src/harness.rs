use std::cell::RefCell;
use rune::{FrameEncoded, FrameOutcome};
use spike_common::{Args, Recorder, Scenario};

#[derive(Default)]
struct Extra {
    drawn: u64,
    unchanged: u64,
    skipped: u64,
    update_ms: Vec<f64>,
    encode_ms: Vec<f64>,
}

thread_local! {
    static REC: RefCell<Option<Recorder>> = const { RefCell::new(None) };
    static START: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static BEGAN: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static LOADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static EXTRA: RefCell<Extra> = RefCell::new(Extra::default());
}

pub fn init(args: &Args) {
    let name = scenario_name(args);
    REC.with(|r| *r.borrow_mut() = Some(Recorder::new("rune", name)));
    START.with(|s| s.set(Some(std::time::Instant::now())));
    notes();
}

fn scenario_name(args: &Args) -> &'static str {
    match args.scenario {
        Scenario::Idle => "idle",
        Scenario::Video => "video",
        Scenario::List => "list",
        Scenario::Editor => "editor",
        Scenario::Widgets => "widgets",
        Scenario::Ui => "ui",
    }
}

fn notes() {
    note("backend", "wgpu (Vulkan, adapter chosen by rune)");
    note("frame_cpu_covers", "poll start (frame begin) to frame submitted (view+layout+paint+encode+submit); excludes present and GPU time");
}

pub fn with_rec<R>(f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    REC.with(|r| r.borrow_mut().as_mut().map(f))
}

pub fn note(k: &str, v: impl ToString) {
    with_rec(|r| r.note(k, v));
}

pub fn elapsed() -> f64 {
    with_rec(|r| r.elapsed_secs()).unwrap_or(0.0)
}

/// Returns true when the debug overlay wants a view refresh.
pub fn frame_begin(phase: &str) -> bool {
    if FIRST.replace(false) {
        let startup = START.with(|s| s.get()).map(|t| t.elapsed().as_secs_f64() * 1e3).unwrap_or(0.0);
        note("startup_ms_before_first_poll", format!("{startup:.0}"));
    }
    with_rec(|r| {
        r.set_phase(phase);
        r.frame_begin();
    });
    BEGAN.set(Some(std::time::Instant::now()));
    crate::ARGS.get().is_some_and(|a| a.debug_overlay) && crate::debug::refresh_due(elapsed())
}

pub fn presented(stream: usize) {
    with_rec(|r| r.presented(stream));
}

pub fn on_encoded(ev: &FrameEncoded) {
    EXTRA.with(|e| {
        let mut e = e.borrow_mut();
        match ev.outcome() {
            FrameOutcome::Drawn => {
                if !LOADED.get() {
                    let first = START.with(|s| s.get()).map(|t| t.elapsed().as_secs_f64() * 1e3).unwrap_or(0.0);
                    note("first_frame_ms_since_process_start", format!("{first:.0}"));
                    note("load_ms", format!("{first:.0}"));
                    note("clock", "restarted after the first drawn frame; startup and the first frame are not in the numbers");
                    with_rec(Recorder::restart);
                    LOADED.set(true);
                    return;
                }
                e.drawn += 1;
                e.update_ms.extend(ev.update_ms());
                e.encode_ms.extend(ev.encode_ms());
                drop(e);
                if let Some(b) = BEGAN.get() {
                    crate::debug::record_frame(b.elapsed().as_secs_f64() * 1e3, ev.update_ms().unwrap_or(0.0), ev.encode_ms().unwrap_or(0.0));
                }
                with_rec(|r| r.frame_end());
            }
            FrameOutcome::Unchanged => {
                e.unchanged += 1;
                crate::debug::record_unchanged();
            }
            FrameOutcome::Skipped => e.skipped += 1,
            _ => {}
        }
    });
}

fn stats(v: &[f64]) -> String {
    if v.is_empty() {
        return "n/a".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let q = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
    format!("mean {:.3} p50 {:.3} p95 {:.3} max {:.3}", s.iter().sum::<f64>() / s.len() as f64, q(0.5), q(0.95), s[s.len() - 1])
}

pub fn finish(args: &Args, produced: &[u64]) {
    EXTRA.with(|e| {
        let e = e.borrow();
        note("frames_drawn", e.drawn);
        note("frames_unchanged_timer_only", e.unchanged);
        note("frames_skipped", e.skipped);
        note("update_ms", stats(&e.update_ms));
        note("encode_ms", stats(&e.encode_ms));
    });
    if let Some(path) = &args.out {
        with_rec(|r| {
            if let Err(e) = r.write(path, produced) {
                eprintln!("cannot write {}: {e}", path.display());
            }
        });
    }
}

pub fn done(args: &Args, t: f64) -> bool {
    t >= args.duration.as_secs_f64()
}

/// Seconds since the first frame was drawn, or None while still loading.
pub fn since_first_frame() -> Option<f64> {
    LOADED.get().then(elapsed)
}

/// Polls again by the end of the run, which the clock restart after the first frame moves.
pub fn wake_at_end(args: &Args, tx: &mut rune::Tx) {
    let left = args.duration.as_secs_f64() - elapsed();
    tx.wake_after(std::time::Duration::from_secs_f64(left.max(0.001)));
}
