use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, canvas, div, px, rgb};
use spike_common::{Args, Recorder, StreamHandle};
use std::cell::RefCell;
use std::cell::Cell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone)]
pub struct Harness {
    pub rec: Rc<RefCell<Recorder>>,
    pub args: Args,
    pub streams: Rc<Vec<StreamHandle>>,
    begin_at: Rc<Cell<Instant>>,
    frame_ms: Rc<RefCell<VecDeque<f64>>>,
    #[cfg(feature = "devtools")]
    frame_events: Rc<RefCell<Option<gpui::FrameTimingCollector>>>,
    #[cfg(feature = "devtools")]
    last_event_lines: Rc<RefCell<Vec<String>>>,
}

impl Harness {
    pub fn new(args: Args, streams: Vec<StreamHandle>) -> Self {
        let scenario = format!("{:?}", args.scenario).to_lowercase();
        Self { rec: Rc::new(RefCell::new(Recorder::new("gpui", &scenario))), args, streams: Rc::new(streams),
            begin_at: Rc::new(Cell::new(Instant::now())),
            frame_ms: Rc::default(),
            #[cfg(feature = "devtools")]
            frame_events: Rc::default(),
            #[cfg(feature = "devtools")]
            last_event_lines: Rc::default(),
        }
    }

    pub fn begin(&self, phase: &str) {
        let mut r = self.rec.borrow_mut();
        r.set_phase(phase);
        r.frame_begin();
        self.begin_at.set(Instant::now());
    }

    pub fn end_marker(&self) -> impl IntoElement + use<> {
        let (rec, begin, ms) = (self.rec.clone(), self.begin_at.clone(), self.frame_ms.clone());
        canvas(
            |_, _, _| {},
            move |_, _, _, _| {
                rec.borrow_mut().frame_end();
                let mut ms = ms.borrow_mut();
                ms.push_back(begin.get().elapsed().as_secs_f64() * 1e3);
                if ms.len() > 120 {
                    ms.pop_front();
                }
            },
        )
        .absolute()
        .size(px(1.0))
    }

    pub fn elapsed(&self) -> f64 {
        self.rec.borrow().elapsed_secs()
    }

    pub fn duration_secs(&self) -> f64 {
        self.args.duration.as_secs_f64()
    }

    pub fn schedule_exit(&self, cx: &mut App) {
        let this = self.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(this.args.duration).await;
            this.finish();
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    pub fn finish(&self) {
        let produced: Vec<u64> = self.streams.iter().map(StreamHandle::produced).collect();
        let path: PathBuf = self.args.out.clone().unwrap_or_else(|| "results/gpui.json".into());
        if let Err(e) = self.rec.borrow().write(&path, &produced) {
            eprintln!("cannot write {}: {e}", path.display());
        }
    }

}

impl Harness {
    pub fn debug_overlay(&self, window: &mut Window) -> Option<AnyElement> {
        if !self.args.debug_overlay {
            return None;
        }
        let ms = self.frame_ms.borrow();
        let mut sorted: Vec<f64> = ms.iter().copied().collect();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let mean = sorted.iter().sum::<f64>() / sorted.len().max(1) as f64;
        let p95 = sorted.get(sorted.len().saturating_sub(1) * 95 / 100).copied().unwrap_or(0.0);
        let mut lines = vec![format!("view frame cpu ms (last {}): mean {mean:.2} p95 {p95:.2}", ms.len())];
        lines.extend(self.devtools_lines(window));
        let mut bars = div().flex().flex_row().items_end().h(px(48.0));
        for v in ms.iter() {
            let color = if *v > 16.7 { 0xff4040 } else { 0x40ff40 };
            bars = bars.child(div().w(px(2.0)).h(px((*v as f32 * 3.0).min(48.0))).bg(rgb(color)));
        }
        let mut panel = div().absolute().top(px(8.0)).right(px(560.0)).w(px(440.0)).p_2().bg(rgb(0x000000)).text_color(rgb(0x40ff40)).text_xs().flex().flex_col().gap_1().child(bars);
        for l in lines {
            panel = panel.child(l);
        }
        Some(panel.into_any_element())
    }

    #[cfg(not(feature = "devtools"))]
    fn devtools_lines(&self, _window: &mut Window) -> Vec<String> {
        vec!["(build with --features devtools for draw phases, present time, primitive counts)".into()]
    }

    #[cfg(feature = "devtools")]
    fn devtools_lines(&self, window: &mut Window) -> Vec<String> {
        use gpui::FrameEvent;
        let mut collector = self.frame_events.borrow_mut();
        let collector = collector.get_or_insert_with(gpui::FrameTimingCollector::new);
        let mut lines = self.last_event_lines.borrow_mut();
        let events = collector.collect_unseen();
        if let Some(FrameEvent::Draw(d)) = events.iter().rev().find(|e| matches!(e, FrameEvent::Draw(_))) {
            let p = d.phases;
            lines.retain(|l| !l.starts_with("draw "));
            lines.insert(0, format!("draw {:.2} ms (layout {:.2} prepaint {:.2} paint {:.2}) invalidations {} refresh_interval {:?}", d.draw_duration().as_secs_f64() * 1e3, p.request_layout.as_secs_f64() * 1e3, p.prepaint.as_secs_f64() * 1e3, p.paint.as_secs_f64() * 1e3, d.invalidations, d.refresh_interval));
        }
        if let Some(FrameEvent::Present(p)) = events.iter().rev().find(|e| matches!(e, FrameEvent::Present(_))) {
            lines.retain(|l| !l.starts_with("present "));
            lines.push(format!("present {:.2} ms", p.present_duration().as_secs_f64() * 1e3));
        }
        let s = window.rendered_scene();
        let mut out = lines.clone();
        out.push(format!(
            "last scene: quads {} shadows {} paths {} underlines {} mono {} subpx {} poly {} surfaces {}",
            s.quads.len(), s.shadows.len(), s.paths.len(), s.underlines.len(), s.monochrome_sprites.len(), s.subpixel_sprites.len(), s.polychrome_sprites.len(), s.surfaces.len()
        ));
        out
    }

    #[cfg(feature = "devtools")]
    pub fn enable_devtools(&self, window: &mut Window, cx: &mut App) {
        if self.args.debug_overlay {
            gpui::profiler::set_trace_enabled(true);
            window.set_debug_frame_overlay_mode(gpui::DebugFrameOverlayMode::Full);
            if std::env::var_os("SPIKE_INSPECTOR").is_some() {
                window.toggle_inspector(cx);
            }
        }
    }

    #[cfg(not(feature = "devtools"))]
    pub fn enable_devtools(&self, _window: &mut Window, _cx: &mut App) {}
}
