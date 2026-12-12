use std::time::Duration;

use zelazo_example_dashboard::metrics::Sampler;
use zelazo_example_dashboard::{Dashboard, HISTORY, Msg, run, still};
use zelazo_ir::Primitive;
use zelazo_test::Harness;

fn points(h: &Harness<Dashboard>, key: &str) -> usize {
    match h.runtime().node().find(&key.into()).map(|node| &node.kind) {
        Some(Primitive::Polyline(line)) => line.points.len(),
        _ => 0,
    }
}

#[test]
fn two_minutes_of_readings_show_as_cards_and_chart_lines() {
    let mut h = Harness::new(still()).size(820, 620);
    h.assert_clean();
    assert_eq!(points(&h, "history-series-0"), HISTORY);
    assert_eq!(points(&h, "history-series-1"), HISTORY);
    assert!(h.text("cpu-value").unwrap().ends_with(" %"));
    let first_x = h.text("history-tick-x-0-label");
    assert_eq!(first_x.as_deref(), Some("-120"), "the chart spans two minutes back");
}

#[test]
fn readings_arrive_by_a_chain_of_tasks_and_pause_stops_it() {
    let mut dashboard = Dashboard::new();
    dashboard.tick = Duration::ZERO;
    let mut h = Harness::new(dashboard).size(820, 620);
    let (sample, sampler) = Sampler::Synthetic { tick: 0 }.read();
    h.send(Msg::Sampled(sample, sampler));
    for _ in 0..5 {
        assert_eq!(h.runtime_mut().pump(), 1, "each reading schedules the next");
    }
    assert_eq!(h.app().history.len(), 6);
    h.click("pause").unwrap();
    h.runtime_mut().pump();
    assert_eq!(h.runtime_mut().pump(), 0, "paused: no next reading");
    h.click("pause").unwrap();
    assert_eq!(h.runtime_mut().pump(), 1, "resumed");
    h.assert_clean();
}

#[test]
fn the_command_line_writes_a_picture() {
    let dir = std::env::temp_dir().join(format!("zelazo-dashboard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("dashboard.png");
    assert!(
        run(["--png", path.to_str().unwrap()].map(String::from))
            .unwrap()
            .starts_with("wrote")
    );
    std::fs::remove_dir_all(&dir).unwrap();
    run(["--bogus".to_owned()]).unwrap_err();
}
