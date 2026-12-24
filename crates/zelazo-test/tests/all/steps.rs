//! `StepRecorder` writes one line of `steps.tsv` per step, with the group and the phase it was given.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, STEPS_HEADER, StepRecorder};
use zelazo_widgets::{button, virtual_list};

struct Counter(u32);

impl App for Counter {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        Element::container("root").child(button(cx, "add", "Add").on_press(()))
    }
}

#[test]
fn every_step_is_a_line_with_its_group_and_phase_and_a_missing_control_is_a_failure() {
    let dir = std::env::temp_dir().join(format!("zelazo_steps_{}", std::process::id()));
    let mut recorder = StepRecorder::new(&dir, &[("add", "ADDING one")]).unwrap();
    let mut ui = Harness::new(Counter(0)).size(200, 100);
    recorder.begin_group("counter", "with nothing");
    recorder.click(&mut ui, "add", "add");
    recorder.click(&mut ui, "add", "add");
    assert!(!recorder.click_if_present(&mut ui, "missing", "nowhere"));
    recorder.click(&mut ui, "missing", "nowhere");
    recorder.finish();

    assert_eq!(ui.app().0, 2);
    assert_eq!(recorder.failures(), 1);
    let steps = std::fs::read_to_string(dir.join("steps.tsv")).unwrap();
    let lines: Vec<Vec<&str>> = steps.lines().map(|line| line.split('\t').collect()).collect();
    assert_eq!(lines.first().unwrap().join("\t"), STEPS_HEADER);
    assert_eq!(lines.len(), 4, "{steps}");
    assert_eq!(lines[1][..2], ["counter", "add"]);
    assert_eq!(lines[3][..2], ["counter", "missing"]);
    assert_eq!(lines[3].last(), Some(&"0"));
    assert!(
        std::fs::read_to_string(dir.join("current.txt"))
            .unwrap()
            .contains("missing")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

struct Rows;

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        virtual_list(cx, "rows", "Rows", 1000, 20.0)
            .height(200.0)
            .build(|row| Element::text(format!("row-{row}"), format!("Row {row}")))
    }
}

#[test]
fn the_patterns_take_a_step_for_every_frame_and_move_the_list() {
    let dir = std::env::temp_dir().join(format!("zelazo_patterns_{}", std::process::id()));
    let mut recorder = StepRecorder::new(&dir, &[]).unwrap();
    let mut ui = Harness::new(Rows).size(200, 200).drag_scrolls(true);
    let offset = |ui: &Harness<Rows>| ui.runtime().ui().scroll.get(&"rows".into()).map_or(0.0, |at| at.y);
    recorder.begin_group("rows", "");
    recorder.wheel_sweep(&mut ui, "wheel", "rows", 60.0, 5);
    assert_eq!(offset(&ui), 0.0, "there and back");
    recorder.walk_pointer(&mut ui, "walk", "rows", 7);
    recorder.click_burst(&mut ui, "burst", "rows", 3);
    recorder.flick(&mut ui, "flick", "rows", 120.0, 4);
    assert!(offset(&ui) > 120.0, "it glides on: {}", offset(&ui));
    assert!(!ui.gliding());
    recorder.finish();

    assert_eq!(recorder.failures(), 0);
    let steps = std::fs::read_to_string(dir.join("steps.tsv")).unwrap();
    let count = |phase: &str| {
        steps
            .lines()
            .filter(|line| line.split('\t').nth(1) == Some(phase))
            .count()
    };
    assert_eq!((count("wheel"), count("walk"), count("burst")), (10, 7, 3));
    assert!(count("flick") > 6, "a press, four moves, the release and the glide");
    std::fs::remove_dir_all(dir).unwrap();
}
