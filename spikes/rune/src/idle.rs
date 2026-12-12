use rune::{AppSpec, Tx};

use crate::form::{self, Form};
use crate::{WINDOW, harness};

fn poll(_: &mut Form, _: f64, tx: &mut Tx) -> bool {
    let args = crate::args();
    let t = harness::elapsed();
    let due = harness::frame_begin(if t < 2.0 { "warmup" } else { "idle" });
    if harness::done(args, t) {
        harness::finish(args, &[]);
        tx.quit();
    } else {
        harness::wake_at_end(args, tx);
    }
    due
}

fn init() -> Form {
    let mut form = Form::default();
    if std::env::var_os("SPIKE_RUNE_IDLE_FOCUS").is_some() {
        form.name.focused = true;
        harness::note("idle_variant", "text input focused (caret shown)");
    }
    form
}

pub fn run() {
    crate::run(AppSpec { poll: Some(poll), ..AppSpec::new("idle", WINDOW, init, form::view) });
}
