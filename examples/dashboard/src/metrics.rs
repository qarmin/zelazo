//! Where the numbers come from: the system's counters on Linux (/proc), a made-up machine that behaves the same on
//! every run (tests, pictures, systems without /proc), or with the feature `mock` a scenario file replayed in place
//! of the machine (`crate::mock`).

#[cfg(feature = "mock")]
use std::sync::Arc;

#[cfg(feature = "mock")]
use zelazo_app::Scenario;

/// One reading of the machine.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    /// Share of CPU time spent working since the previous reading, 0 to 100.
    pub cpu: f64,
    /// Share of memory in use, 0 to 100.
    pub memory: f64,
    pub memory_total_kb: u64,
    /// The one-minute load average.
    pub load: f64,
}

/// The CPU counters a share is computed from: busy and total jiffies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}

/// The state a sampler carries from one reading to the next.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(feature = "mock"), derive(Eq))]
pub enum Sampler {
    Proc {
        previous: Option<CpuTimes>,
    },
    Synthetic {
        tick: u64,
    },
    #[cfg(feature = "mock")]
    /// The scenario's answer `tick` readings in, each reading one tick of `tick_ms` later than the one before.
    Scenario {
        scenario: Arc<Scenario<Sample>>,
        tick: u64,
        tick_ms: u64,
    },
}

impl Sample {
    /// What every source must give, live or mocked: the contract the tests hold both to.
    pub fn is_plausible(&self) -> bool {
        (0.0..=100.0).contains(&self.cpu)
            && (0.0..=100.0).contains(&self.memory)
            && self.load.is_finite()
            && self.load >= 0.0
    }
}

/// The first line of /proc/stat: user, nice, system, idle, iowait, irq, softirq, steal.
pub fn parse_cpu(stat: &str) -> Option<CpuTimes> {
    let line = stat.lines().next()?.strip_prefix("cpu ")?;
    let values: Vec<u64> = line.split_whitespace().filter_map(|value| value.parse().ok()).collect();
    let total: u64 = values.iter().take(8).sum();
    let idle = values.get(3).copied().unwrap_or(0) + values.get(4).copied().unwrap_or(0);
    Some(CpuTimes {
        busy: total.saturating_sub(idle),
        total,
    })
}

/// Total and available memory in kB from /proc/meminfo.
pub fn parse_memory(meminfo: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        meminfo
            .lines()
            .find_map(|line| line.strip_prefix(name)?.split_whitespace().next()?.parse::<u64>().ok())
    };
    Some((field("MemTotal:")?, field("MemAvailable:")?))
}

fn share(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 * 100.0 / whole as f64).clamp(0.0, 100.0)
    }
}

impl Sampler {
    /// The real counters where /proc exists, the made-up machine elsewhere.
    pub fn system() -> Self {
        if std::path::Path::new("/proc/stat").exists() {
            Self::Proc { previous: None }
        } else {
            Self::Synthetic { tick: 0 }
        }
    }

    /// A reading and the sampler for the next one. The first CPU share of /proc counts since boot.
    pub fn read(self) -> (Sample, Self) {
        match self {
            Self::Proc { previous } => {
                let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
                let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
                let loadavg = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
                let now = parse_cpu(&stat).unwrap_or_default();
                let before = previous.unwrap_or_default();
                let cpu = share(
                    now.busy.saturating_sub(before.busy),
                    now.total.saturating_sub(before.total),
                );
                let (total, available) = parse_memory(&meminfo).unwrap_or((0, 0));
                let load = loadavg
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0);
                let sample = Sample {
                    cpu,
                    memory: share(total.saturating_sub(available), total),
                    memory_total_kb: total,
                    load,
                };
                (sample, Self::Proc { previous: Some(now) })
            }
            Self::Synthetic { tick } => {
                let t = tick as f64 / 10.0;
                let sample = Sample {
                    cpu: (35.0 + 25.0 * t.sin() + 10.0 * (t * 2.7).sin()).clamp(0.0, 100.0),
                    memory: 52.0 + 8.0 * (t / 6.0).sin(),
                    memory_total_kb: 16 * 1024 * 1024,
                    load: 1.2 + 0.8 * (t / 3.0).sin().abs(),
                };
                (sample, Self::Synthetic { tick: tick + 1 })
            }
            #[cfg(feature = "mock")]
            Self::Scenario {
                scenario,
                tick,
                tick_ms,
            } => {
                let sample = scenario.at(tick * tick_ms).copied().unwrap_or(Sample {
                    cpu: 0.0,
                    memory: 0.0,
                    memory_total_kb: 0,
                    load: 0.0,
                });
                let next = Self::Scenario {
                    scenario,
                    tick: tick + 1,
                    tick_ms,
                };
                (sample, next)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_text_parses_into_shares() {
        let first = parse_cpu("cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 1 2 3").unwrap();
        assert_eq!(first, CpuTimes { busy: 150, total: 1000 });
        let second = parse_cpu("cpu  250 0 100 1550 100 0 0 0 0 0").unwrap();
        assert_eq!(share(second.busy - first.busy, second.total - first.total), 20.0);
        assert_eq!(
            parse_memory("MemTotal:  1000 kB\nMemFree: 1 kB\nMemAvailable:  250 kB\n"),
            Some((1000, 250))
        );
        assert_eq!(parse_cpu("garbage"), None);
    }

    #[test]
    fn the_made_up_machine_stays_in_range_and_moves() {
        let mut sampler = Sampler::Synthetic { tick: 0 };
        let mut cpus = Vec::new();
        for _ in 0..200 {
            let (sample, next) = sampler.read();
            assert!((0.0..=100.0).contains(&sample.cpu) && (0.0..=100.0).contains(&sample.memory));
            cpus.push(sample.cpu);
            sampler = next;
        }
        assert!(cpus.iter().copied().fold(0.0, f64::max) - cpus.iter().copied().fold(100.0, f64::min) > 20.0);
    }
}
