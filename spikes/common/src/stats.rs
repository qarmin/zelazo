use crate::cpu;
use std::collections::BTreeMap;
use std::time::Instant;

/// Records per-frame timings. Usage in the toolkit's frame callback:
/// `rec.frame_begin(); ...build/draw UI...; rec.frame_end();` and `rec.presented(stream)` for each new video frame shown.
/// `frame_end` should be as late as the toolkit allows (after its own paint/tessellate step if reachable); note in `notes`
/// what it covers. Anything the toolkit does after the callback (GPU submit, swap) is only visible in `process_cpu_secs`.
pub struct Recorder {
    toolkit: String,
    scenario: String,
    start: Instant,
    cpu_start: f64,
    begin: Option<Instant>,
    last_begin: Option<Instant>,
    phase: String,
    cpu_ms: BTreeMap<String, Vec<f64>>,
    interval_ms: BTreeMap<String, Vec<f64>>,
    phase_wall: BTreeMap<String, (Instant, f64)>,
    presented: Vec<u64>,
    notes: BTreeMap<String, String>,
}

impl Recorder {
    pub fn new(toolkit: &str, scenario: &str) -> Self {
        Self {
            toolkit: toolkit.into(),
            scenario: scenario.into(),
            start: Instant::now(),
            cpu_start: cpu::process_cpu_secs(),
            begin: None,
            last_begin: None,
            phase: "main".into(),
            cpu_ms: BTreeMap::new(),
            interval_ms: BTreeMap::new(),
            phase_wall: BTreeMap::new(),
            presented: Vec::new(),
            notes: BTreeMap::new(),
        }
    }

    pub fn elapsed_secs(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Drops everything measured so far and starts the clocks again; notes stay.
    pub fn restart(&mut self) {
        self.start = Instant::now();
        self.cpu_start = cpu::process_cpu_secs();
        self.begin = None;
        self.last_begin = None;
        self.cpu_ms.clear();
        self.interval_ms.clear();
        self.phase_wall.clear();
        self.presented.clear();
    }

    pub fn note(&mut self, k: &str, v: impl ToString) {
        self.notes.insert(k.into(), v.to_string());
    }

    pub fn set_phase(&mut self, name: &str) {
        if self.phase != name {
            self.phase = name.into();
            self.last_begin = None;
            self.phase_wall.entry(name.into()).or_insert((Instant::now(), cpu::process_cpu_secs()));
        }
    }

    pub fn frame_begin(&mut self) {
        let now = Instant::now();
        if let Some(prev) = self.last_begin {
            self.interval_ms.entry(self.phase.clone()).or_default().push((now - prev).as_secs_f64() * 1e3);
        }
        self.last_begin = Some(now);
        self.begin = Some(now);
    }

    pub fn frame_end(&mut self) {
        if let Some(b) = self.begin.take() {
            self.cpu_ms.entry(self.phase.clone()).or_default().push(b.elapsed().as_secs_f64() * 1e3);
        }
    }

    pub fn presented(&mut self, stream: usize) {
        if self.presented.len() <= stream {
            self.presented.resize(stream + 1, 0);
        }
        self.presented[stream] += 1;
    }

    pub fn frames(&self) -> usize {
        self.cpu_ms.values().map(Vec::len).sum()
    }

    /// JSON document; `produced[i]` is `StreamHandle::produced()` for stream i (empty for non-video scenarios).
    pub fn finish_json(&self, produced: &[u64]) -> String {
        let wall = self.start.elapsed().as_secs_f64();
        let cpu = cpu::process_cpu_secs() - self.cpu_start;
        let mut o = String::new();
        o.push_str("{\n");
        o.push_str(&format!("  \"toolkit\": {:?},\n  \"scenario\": {:?},\n", self.toolkit, self.scenario));
        o.push_str(&format!("  \"wall_secs\": {wall:.3},\n  \"process_cpu_secs\": {cpu:.3},\n  \"cpu_percent_of_one_core\": {:.1},\n", cpu / wall * 100.0));
        o.push_str(&format!("  \"peak_rss_mib\": {:.0},\n  \"threads\": {},\n  \"frames_total\": {},\n", cpu::peak_rss_mib(), cpu::thread_count(), self.frames()));
        o.push_str("  \"phases\": {\n");
        let phases: Vec<&String> = self.cpu_ms.keys().collect();
        for (pi, p) in phases.iter().enumerate() {
            let c = &self.cpu_ms[*p];
            let empty = Vec::new();
            let iv = self.interval_ms.get(*p).unwrap_or(&empty);
            o.push_str(&format!("    {:?}: {{\"frames\": {}, \"frame_cpu_ms\": {}, \"frame_interval_ms\": {}}}", p, c.len(), pct(c), pct(iv)));
            o.push_str(if pi + 1 < phases.len() { ",\n" } else { "\n" });
        }
        o.push_str("  },\n  \"streams\": [");
        let n = self.presented.len().max(produced.len());
        for i in 0..n {
            let pr = self.presented.get(i).copied().unwrap_or(0);
            let pd = produced.get(i).copied().unwrap_or(0);
            o.push_str(&format!("{}{{\"presented\": {pr}, \"produced\": {pd}}}", if i == 0 { "" } else { ", " }));
        }
        o.push_str("],\n  \"notes\": {");
        for (i, (k, v)) in self.notes.iter().enumerate() {
            o.push_str(&format!("{}{k:?}: {v:?}", if i == 0 { "" } else { ", " }));
        }
        o.push_str("}\n}\n");
        o
    }

    pub fn write(&self, path: &std::path::Path, produced: &[u64]) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.finish_json(produced))
    }
}

fn pct(v: &[f64]) -> String {
    if v.is_empty() {
        return "null".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let q = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
    let mean = s.iter().sum::<f64>() / s.len() as f64;
    format!("{{\"mean\": {mean:.3}, \"p50\": {:.3}, \"p95\": {:.3}, \"p99\": {:.3}, \"max\": {:.3}}}", q(0.5), q(0.95), q(0.99), s[s.len() - 1])
}
