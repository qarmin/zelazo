//! `StepRecorder` writes one line of `steps.tsv` per step, with the group and the phase it was given.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, STEPS_HEADER, StepRecorder};
use zelazo_widgets::button;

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
