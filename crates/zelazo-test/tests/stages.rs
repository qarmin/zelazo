//! `Harness::stages` says where the time of the last frame went, so a slow frame names its slow stage.
use std::time::{Duration, Instant};

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, Stages, WindowStats};

// Long enough that a first frame under qemu, which also loads the fonts, stays well below it.
const SLOW_VIEW: Duration = Duration::from_millis(50);
const SLOW_US: u64 = 50_000;

struct Slow(bool);

impl App for Slow {
    type Msg = bool;

    fn update(&mut self, slow: bool) -> Task<bool> {
        self.0 = slow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        if self.0 {
            std::thread::sleep(SLOW_VIEW);
        }
        Element::container("root").child(Element::container("box"))
    }
}

#[test]
fn a_slow_view_shows_in_the_view_stage_and_nowhere_else() {
    let mut ui = Harness::new(Slow(false)).size(200, 100);
    assert_eq!(ui.stages(), Stages::default(), "no frame yet");
    ui.rect("box").unwrap();
    assert!(ui.stages().view_us < SLOW_US, "{:?}", ui.stages());

    let started = Instant::now();
    ui.send(true);
    ui.rect("box").unwrap();
    let elapsed = u64::try_from(started.elapsed().as_micros()).unwrap();
    let stages = ui.stages();
    assert!(stages.view_us >= SLOW_US, "{stages:?}");
    // Counted in a second stage too, the time of the view would not fit. The other stages have no limit of their own: on
    // a busy machine any of them can take longer than the view.
    assert!(stages.total_us() <= elapsed, "{stages:?} of {elapsed}");
}

#[test]
fn window_stats_written_before_the_stages_still_read() {
    let mut value = serde_json::to_value(WindowStats::default()).unwrap();
    value.as_object_mut().unwrap().remove("stages");
    let read: WindowStats = serde_json::from_value(value).unwrap();
    assert_eq!(read.stages, Stages::default());
}
