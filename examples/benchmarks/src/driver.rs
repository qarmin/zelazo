//! The driver: a thread in the same process that talks to the window's control socket like any test would. For each
//! scenario after the first it presses the shortcut to the next page, waits until the window presented that page,
//! lets it settle, then for a few seconds turns the wheel or types a key once a frame where the
//! scenario needs it and counts the frames the window presented, with the time each took to paint and the gap between
//! presented frames (what the other frontends report as their frame time).

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use zelazo_protocol::{InputDto, KeyDto, ModifiersDto};

use crate::scenes::Scenario;

const SETTLE: Duration = Duration::from_millis(700);
/// A window that does not answer within this is stuck (the CPU renderer under four 1080p streams): the run fails
/// with that, instead of hanging until the runner's timeout.
const ANSWER_WITHIN: Duration = Duration::from_secs(20);
/// How far one turn of the wheel moves, and how many turns go one way before it turns back.
const TURN: f64 = 400.0;
const TURNS_ONE_WAY: u32 = 300;
/// How long a page may take to appear: 20 000 buttons built for the first time in a debug build take seconds.
const SHOWN_WITHIN_MS: u64 = 15_000;

/// What one scenario reached.
#[derive(Clone, Debug)]
pub struct Measured {
    pub scenario: Scenario,
    pub fps: f64,
    pub paint_median_ms: f64,
    pub paint_worst_ms: f64,
    pub paint_p95_ms: f64,
    pub paint_p99_ms: f64,
    /// Median, p95 and worst gap between presented frames; `None` for a still screen.
    pub interval_ms: Option<(f64, f64, f64)>,
    pub frames: u64,
}

/// One reading of the window's counters.
#[derive(Clone, Copy)]
struct Sample {
    frames: u64,
    lost: u64,
    paint_us: u64,
    interval_us: u64,
}

struct Socket(PathBuf);

impl Socket {
    fn call(&self, method: &str, params: &Value) -> Result<Value, String> {
        let mut stream = UnixStream::connect(&self.0).map_err(|error| error.to_string())?;
        stream
            .set_read_timeout(Some(ANSWER_WITHIN))
            .map_err(|error| error.to_string())?;
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        writeln!(stream, "{request}").map_err(|error| error.to_string())?;
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        let answer: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
        match answer.get("error") {
            Some(error) => Err(error.to_string()),
            None => Ok(answer.get("result").cloned().unwrap_or(Value::Null)),
        }
    }

    fn window(&self, params: &Value) -> Result<Sample, String> {
        let stats = self.call("window", params)?;
        let number = |name: &str| stats.get(name).and_then(Value::as_u64).unwrap_or(0);
        Ok(Sample {
            frames: number("presented_frames"),
            lost: number("lost_frames"),
            paint_us: number("last_paint_us"),
            interval_us: number("last_interval_us"),
        })
    }

    /// Steps to the next scenario's page, as Ctrl+PageDown does.
    fn next_page(&self) -> Result<(), String> {
        let input = InputDto::Key {
            key: KeyDto::PageDown,
            modifiers: ModifiersDto {
                ctrl: true,
                ..ModifiersDto::default()
            },
        };
        let params = serde_json::to_value(input).map_err(|error| error.to_string())?;
        self.call("input", &params).map(drop)
    }

    /// Shows `scenario`: the first is on screen from the start, every other is the next page. Returns once the
    /// page is in the view and, for a page stepped to, the window presented a frame after the step.
    fn show(&self, scenario: Scenario, first: bool) -> Result<(), String> {
        let before = self.window(&json!({}))?.frames;
        if !first {
            self.next_page()?;
        }
        self.call(
            "wait",
            &json!({"target": {"key": scenario.page()}, "timeout_ms": SHOWN_WITHIN_MS}),
        )?;
        let deadline = Instant::now() + Duration::from_millis(SHOWN_WITHIN_MS);
        while !first && self.window(&json!({}))?.frames <= before {
            if Instant::now() > deadline {
                return Err(format!("the window did not present the page of {scenario}"));
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// The centre of a node, where the wheel turns.
    fn centre(&self, key: &str) -> Result<(f64, f64), String> {
        let tree = self.call("tree", &json!({}))?;
        let nodes = tree.get("nodes").and_then(Value::as_array).cloned().unwrap_or_default();
        let rect = nodes
            .iter()
            .find(|node| node.get("key").and_then(Value::as_str) == Some(key))
            .and_then(|node| node.get("rect").cloned())
            .ok_or_else(|| format!("no node {key}"))?;
        let at = |name: &str| rect.get(name).and_then(Value::as_f64).unwrap_or(0.0);
        Ok((at("x") + at("width") / 2.0, at("y") + at("height") / 2.0))
    }
}

/// The value `share` of the way up the sorted `values` (0.5 is the median).
fn percentile(values: &mut [f64], share: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let last = values.len().saturating_sub(1);
    values
        .get(((last as f64) * share).round() as usize)
        .copied()
        .unwrap_or(0.0)
}

/// Down for as many turns as then up, so the page is back at its top before it goes down again and no turn pushes
/// against the top.
fn way(turn: u32) -> f64 {
    if (turn / TURNS_ONE_WAY).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

/// Which window of `two_windows` stalls, and whether its frames were built and lost or never asked for: presented
/// and lost frames of the main and the second window.
#[expect(
    clippy::print_stderr,
    reason = "a diagnostic beside the results, which stdout carries"
)]
fn tell_windows(main: (u64, u64), second: (u64, u64)) {
    eprintln!(
        "two_windows: main presented {} lost {}, second presented {} lost {}",
        main.0, main.1, second.0, second.1
    );
}

/// Shows `scenario`, the first already on screen and every other the next page, and measures it.
fn measure(socket: &Socket, scenario: Scenario, first: bool, seconds: f64) -> Result<Measured, String> {
    let video = scenario.video();
    if let Some(mode) = video {
        mode.ring();
    }
    crate::video::send_frames(video);
    socket.show(scenario, first)?;
    thread::sleep(SETTLE);
    let wheel_at = scenario.wheel().map(|key| socket.centre(key)).transpose()?;
    let typing = scenario.typing();
    if let Some(key) = typing {
        socket.call("input", &json!({"action": "focus", "target": {"key": key}}))?;
    }
    let second = json!({"window": crate::SECOND.0});
    let second_first = (scenario == Scenario::TwoWindows)
        .then(|| socket.window(&second))
        .transpose()?;
    let main_first = socket.window(&json!({}))?;
    let first = main_first.frames;
    let started = Instant::now();
    if scenario == Scenario::Idle {
        thread::sleep(Duration::from_secs_f64(seconds));
        let last = socket.window(&json!({}))?;
        return Ok(still(
            scenario,
            last.frames.saturating_sub(first),
            last.paint_us,
            started.elapsed().as_secs_f64(),
        ));
    }
    let mut paints = Vec::new();
    let mut intervals = Vec::new();
    let mut seen = first;
    let mut note = |sample: Sample, intervals: &mut Vec<f64>| {
        // Only the gap ending at a frame not seen yet: the first one may start before the scenario did.
        if sample.frames > seen && seen > first {
            intervals.push(sample.interval_us as f64 / 1000.0);
        }
        seen = seen.max(sample.frames);
    };
    let mut turns = 0_u32;
    let run_time = Duration::from_secs_f64(seconds);
    while started.elapsed() < run_time {
        let params = match (wheel_at, typing) {
            (Some((x, y)), _) => {
                let dy = TURN * way(turns);
                turns += 1;
                // One turn a frame, as the other toolkits' scripts move the scroll once a frame: the window answers
                // after the frame that shows the turn, so the driver neither spins on the socket nor keeps a core
                // busy asking.
                json!({"wheel": {"x": x, "y": y, "dx": 0.0, "dy": dy}, "next_frame": true})
            }
            (None, Some(key)) => {
                // A letter, then Backspace: the text stays 5 MB however long the run.
                let input = if turns.is_multiple_of(2) {
                    json!({"action": "type_text", "target": {"key": key}, "text": "x"})
                } else {
                    json!({"action": "key", "key": "backspace"})
                };
                turns += 1;
                socket.call("input", &input)?;
                json!({"next_frame": true})
            }
            (None, None) => {
                thread::sleep(Duration::from_millis(20));
                json!({})
            }
        };
        let sample = socket.window(&params)?;
        paints.push(sample.paint_us as f64 / 1000.0);
        note(sample, &mut intervals);
    }
    let elapsed = started.elapsed().as_secs_f64();
    let main_last = socket.window(&json!({}))?;
    let mut frames = main_last.frames.saturating_sub(first);
    if let Some(second_first) = second_first {
        let second_last = socket.window(&second)?;
        let second_frames = second_last.frames.saturating_sub(second_first.frames);
        tell_windows(
            (frames, main_last.lost.saturating_sub(main_first.lost)),
            (second_frames, second_last.lost.saturating_sub(second_first.lost)),
        );
        if frames.min(second_frames) < 2 {
            return Err(format!(
                "a window presented no frames (main {frames}, second {second_frames}): a compositor sends a window \
                 covered by another no frame callbacks, so the run measures nothing"
            ));
        }
        frames = frames.min(second_frames);
    }
    let interval_ms = (!intervals.is_empty()).then(|| {
        let worst = intervals.iter().copied().fold(0.0, f64::max);
        (percentile(&mut intervals, 0.5), percentile(&mut intervals, 0.95), worst)
    });
    let worst = paints.iter().copied().fold(0.0, f64::max);
    Ok(Measured {
        scenario,
        fps: frames as f64 / elapsed,
        paint_median_ms: percentile(&mut paints, 0.5),
        paint_worst_ms: worst,
        paint_p95_ms: percentile(&mut paints, 0.95),
        paint_p99_ms: percentile(&mut paints, 0.99),
        interval_ms,
        frames,
    })
}

/// A still screen is not asked anything while it is measured: polling it would wake it and count the driver's own work.
fn still(scenario: Scenario, frames: u64, paint_us: u64, elapsed: f64) -> Measured {
    let paint = paint_us as f64 / 1000.0;
    Measured {
        scenario,
        fps: frames as f64 / elapsed,
        paint_median_ms: paint,
        paint_worst_ms: paint,
        paint_p95_ms: paint,
        paint_p99_ms: paint,
        interval_ms: None,
        frames,
    }
}

/// Waits for the window, runs the scenarios and returns what they reached, with the graphics the window uses.
pub fn run(path: &Path, scenarios: &[Scenario], seconds: f64) -> Result<(Vec<Measured>, String), String> {
    let socket = Socket(path.to_owned());
    let deadline = Instant::now() + Duration::from_secs(60);
    while socket.window(&json!({})).map_or(0, |sample| sample.frames) == 0 {
        if Instant::now() > deadline {
            return Err("the window did not show a frame within a minute".to_owned());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let measured = scenarios
        .iter()
        .enumerate()
        .map(|(index, scenario)| measure(&socket, *scenario, index == 0, seconds))
        .collect::<Result<Vec<_>, _>>();
    crate::video::send_frames(None);
    let stats = socket.call("window", &json!({}));
    // The window closes and `run_app` returns, also after a failure; ending the process from here would tear the GPU
    // down mid-frame.
    let _ = socket.call("window", &json!({"close": true}));
    let (measured, stats) = (measured?, stats?);
    let backend = format!(
        "{}, drawn by the {}",
        stats
            .get("backend")
            .and_then(Value::as_str)
            .unwrap_or("unknown graphics"),
        stats
            .get("renderer")
            .and_then(Value::as_str)
            .unwrap_or("unknown renderer")
    );
    Ok((measured, backend))
}

/// The results as a table, with the build they come from.
pub fn table(results: &[Measured], backend: &str) -> String {
    let build = if cfg!(debug_assertions) { "debug" } else { "release" };
    let mut lines = vec![
        format!("zelazo benchmarks, {build} build, {backend}"),
        format!(
            "{:<14} {:>8} {:>8} {:>12} {:>11}  what",
            "scenario", "fps", "frames", "paint median", "paint worst"
        ),
    ];
    for result in results {
        lines.push(format!(
            "{:<14} {:>8.1} {:>8} {:>9.2} ms {:>8.2} ms  {}",
            result.scenario.as_str(),
            result.fps,
            result.frames,
            result.paint_median_ms,
            result.paint_worst_ms,
            result.scenario.describe()
        ));
    }
    lines.join("\n")
}

/// The results as CSV lines, `scenario,fps,frames,paint_median_ms,paint_worst_ms,paint_p95_ms,paint_p99_ms,
/// interval_p50_ms,interval_p95_ms,interval_max_ms,backend` (the intervals empty for a still screen),
/// for `tools/benchmark`.
pub fn csv(results: &[Measured], backend: &str) -> String {
    let backend = backend.replace(',', ";");
    results
        .iter()
        .map(|result| {
            let intervals = result.interval_ms.map_or_else(
                || ",,".to_owned(),
                |(p50, p95, max)| format!("{p50:.3},{p95:.3},{max:.3}"),
            );
            format!(
                "{},{:.2},{},{:.3},{:.3},{:.3},{:.3},{intervals},{backend}",
                result.scenario.as_str(),
                result.fps,
                result.frames,
                result.paint_median_ms,
                result.paint_worst_ms,
                result.paint_p95_ms,
                result.paint_p99_ms
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_goes_back_to_the_top_and_never_past_it() {
        let mut offset = 0.0;
        for turn in 0..5 * TURNS_ONE_WAY {
            offset += way(turn);
            assert!(offset >= 0.0, "turn {turn} pushes above the top");
        }
        let round = 2 * TURNS_ONE_WAY;
        assert_eq!((0..round).map(way).sum::<f64>(), 0.0);
    }
}
