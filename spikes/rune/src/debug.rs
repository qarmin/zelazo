use std::cell::RefCell;

use rune::{Color, El, Runtime, col, el, text};

const HISTORY: usize = 120;

#[derive(Default)]
struct Snapshot {
    frame_ms: Vec<f64>,
    update_ms: f64,
    encode_ms: f64,
    drawn: u64,
    unchanged: u64,
    elements: usize,
    visible_text: usize,
    bounds: Vec<[f32; 4]>,
    last_refresh: f64,
    elements_at: f64,
}

thread_local! {
    static SNAP: RefCell<Snapshot> = RefCell::new(Snapshot::default());
}

pub fn record_frame(ms: f64, update_ms: f64, encode_ms: f64) {
    SNAP.with(|s| {
        let mut s = s.borrow_mut();
        s.frame_ms.push(ms);
        if s.frame_ms.len() > HISTORY {
            s.frame_ms.remove(0);
        }
        s.update_ms = update_ms;
        s.encode_ms = encode_ms;
        s.drawn += 1;
    });
}

pub fn record_unchanged() {
    SNAP.with(|s| s.borrow_mut().unchanged += 1);
}

pub fn on_drawn<S>(rt: &Runtime<S>, now: f64) {
    SNAP.with(|s| {
        let mut s = s.borrow_mut();
        if now - s.elements_at < 0.5 {
            return;
        }
        s.elements_at = now;
        let all = rt.elements();
        s.elements = all.len();
        s.bounds = all.iter().filter(|e| e.visible[2] > 1.0 && e.visible[3] > 1.0 && e.key.is_some()).take(600).map(|e| e.visible).collect();
        s.visible_text = all.iter().filter(|e| e.text.is_some() && e.visible[2] > 0.0 && e.visible[3] > 0.0).count();
    });
}

pub fn refresh_due(now: f64) -> bool {
    SNAP.with(|s| {
        let mut s = s.borrow_mut();
        let due = now - s.last_refresh >= 0.25;
        if due {
            s.last_refresh = now;
        }
        due
    })
}

fn bar_color(ms: f64) -> Color {
    if ms < 16.7 {
        Color::WHITE.mix(rune::color::hex("#2ea043").unwrap_or(Color::WHITE), 1.0)
    } else if ms < 33.4 {
        rune::color::hex("#d29922").unwrap_or(Color::WHITE)
    } else {
        rune::color::hex("#da3633").unwrap_or(Color::WHITE)
    }
}

pub fn overlay() -> El {
    SNAP.with(|s| {
        let s = s.borrow();
        let n = s.frame_ms.len().max(1) as f64;
        let mean = s.frame_ms.iter().sum::<f64>() / n;
        let mut sorted = s.frame_ms.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let p95 = sorted.get(((sorted.len() as f64 - 1.0) * 0.95).round() as usize).copied().unwrap_or(0.0);
        let mut graph = el().key("dbg-graph").size(HISTORY as f32 * 2.0, 60.0).fill(Color::WHITE.alpha(0.06));
        for (i, ms) in s.frame_ms.iter().enumerate() {
            let h = (*ms as f32 * 1.2).clamp(1.0, 60.0);
            graph = graph.child(el().size(1.5, h).absolute(i as f32 * 2.0, 60.0 - h).fill(bar_color(*ms)));
        }
        let line = |t: String| text(t).color(Color::WHITE).font(rune::tok::type_::MONO_CAPTION);
        el().key("dbg-overlay").absolute(8.0, 8.0).inert().child(
            col().gap(2.0).padding(6.0).radius(4.0).fill(Color::BLACK.alpha(0.75))
                .child(line(format!("frame ms (poll..submit) mean {mean:.1} p95 {p95:.1}")))
                .child(line(format!("update {:.2} ms, encode {:.2} ms (cpu, no GPU time)", s.update_ms, s.encode_ms)))
                .child(line(format!("frames drawn {} / timer-only {}", s.drawn, s.unchanged)))
                .child(line(format!("elements {} ({} text visible); 1 uber draw call/frame", s.elements, s.visible_text)))
                .child(graph),
        )
    })
}

fn bounds() -> El {
    SNAP.with(|s| {
        let mut layer = el().key("dbg-bounds").absolute(0.0, 0.0).size(0.0, 0.0).inert();
        for [x, y, w, h] in s.borrow().bounds.iter().copied() {
            layer = layer.child(el().absolute(x, y).size(w, h).outline(1.0, 0.0, rune::color::hex("#ff00ff").unwrap_or(Color::WHITE).alpha(0.5)).inert());
        }
        layer
    })
}

pub fn wrap(root: El) -> El {
    if crate::ARGS.get().is_some_and(|a| a.debug_overlay) { el().w_full().h_full().child(root).child(bounds()).child(overlay()) } else { root }
}
