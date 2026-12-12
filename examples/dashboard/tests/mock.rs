//! Mock mode (decision 13): the dashboard driven by a scenario instead of the machine, and the contract that live and
//! mocked readings both keep.

use std::sync::Arc;
use std::time::Duration;

use zelazo_app::Scenario;
use zelazo_example_dashboard::metrics::{Sample, Sampler};
use zelazo_example_dashboard::mock::record;
use zelazo_example_dashboard::{Dashboard, Msg, TICK, run};
use zelazo_test::Harness;

fn overload() -> Arc<Scenario<Sample>> {
    let text = include_str!("../scenarios/overload.json");
    Arc::new(Scenario::parse(text).expect("the shipped scenario parses"))
}

#[test]
fn a_scenario_drives_the_dashboard_reading_by_reading() {
    let mut dashboard = Dashboard::new();
    dashboard.tick = Duration::ZERO;
    let mut h = Harness::new(dashboard).size(820, 620);
    let sampler = Sampler::Scenario {
        scenario: overload(),
        tick: 0,
        tick_ms: TICK.as_millis() as u64,
    };
    let (sample, sampler) = sampler.read();
    h.send(Msg::Sampled(sample, sampler));
    assert_eq!(h.text("cpu-value").as_deref(), Some("20 %"));
    for _ in 0..16 {
        h.runtime_mut().pump();
    }
    assert_eq!(
        h.text("cpu-value").as_deref(),
        Some("100 %"),
        "the scenario's 17th reading"
    );
    assert_eq!(h.text("memory-value").as_deref(), Some("80 %"));
    h.assert_clean();
}

#[test]
fn live_and_mocked_readings_keep_the_same_contract() {
    assert!(overload().steps.iter().all(|step| step.value.is_plausible()));
    let synthetic = record(Sampler::Synthetic { tick: 0 }, 50, 500, || {});
    assert!(synthetic.steps.iter().all(|step| step.value.is_plausible()));
    if std::path::Path::new("/proc/stat").exists() {
        let live = record(Sampler::system(), 3, 500, || {
            std::thread::sleep(Duration::from_millis(20));
        });
        assert!(live.steps.iter().all(|step| step.value.is_plausible()), "{live:?}");
        assert!(live.steps.iter().all(|step| step.value.memory_total_kb > 0));
        let again = Scenario::parse(&live.to_json().unwrap()).unwrap();
        assert_eq!(again, live, "a recording replays as it was read");
    }
}

#[test]
fn the_command_line_records_a_scenario_and_refuses_a_broken_one() {
    let dir = std::env::temp_dir().join(format!("zelazo-dashboard-mock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("recorded.json");
    let args = ["--record", path.to_str().unwrap(), "--readings", "2"].map(String::from);
    assert!(run(args).unwrap().contains("2 readings"));
    let recorded = Scenario::<Sample>::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(recorded.steps.len(), 2);
    assert_eq!(recorded.steps[1].at_ms, 500);
    let broken = dir.join("broken.json");
    std::fs::write(&broken, r#"{"format":1,"steps":[{"at_ms":0,"value":{"cpu":1}}]}"#).unwrap();
    let args = ["--gui", "--scenario", broken.to_str().unwrap()].map(String::from);
    assert!(run(args).unwrap_err().to_string().contains("not valid JSON"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_shipped_scenario_repeats_so_a_window_on_it_keeps_moving() {
    let scenario = overload();
    assert!(scenario.repeat);
    let last = scenario.steps.last().unwrap().at_ms;
    assert_eq!(
        scenario.at(last + 500),
        scenario.at(0),
        "after the last reading it starts over"
    );
}
