//! Mock mode (decision 13), only with the feature `mock`: a scenario file replayed in place of the machine, and
//! `--record`, which writes one from the live counters.

use std::path::PathBuf;
use std::sync::Arc;

use zelazo_app::{Scenario, Step};
use zelazo_shell::cli::{self, CliError};

use crate::metrics::{Sample, Sampler};

pub const USAGE: &str = "
  dashboard --scenario FILE [--gui] ...    the readings of a scenario file in place of the machine
  dashboard --record FILE [--readings N]    N live readings (default 20), 500 ms apart, written as a scenario";

zelazo_ir::named_enum! {
    enum Flag: "option" {
        Scenario => "--scenario",
        Record => "--record",
        Readings => "--readings",
    }
}

pub struct Options {
    scenario: Option<PathBuf>,
    record: Option<PathBuf>,
    readings: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scenario: None,
            record: None,
            readings: 20,
        }
    }
}

impl Options {
    /// Whether `arg` was a mock option (its value taken from `rest`).
    pub fn take(&mut self, arg: &str, rest: &mut impl Iterator<Item = String>) -> Result<bool, CliError> {
        let Ok(flag) = arg.parse::<Flag>() else {
            return Ok(false);
        };
        match flag {
            Flag::Scenario => self.scenario = Some(PathBuf::from(cli::value(arg, rest)?)),
            Flag::Record => self.record = Some(PathBuf::from(cli::value(arg, rest)?)),
            Flag::Readings => {
                self.readings = cli::parsed(arg, rest)?;
                if self.readings == 0 {
                    return Err(CliError::Usage("--readings takes at least 1".to_owned()));
                }
            }
        }
        Ok(true)
    }

    /// Records the live counters when asked to; the result is what to print.
    pub fn record(&self) -> Result<Option<String>, CliError> {
        let Some(path) = &self.record else {
            return Ok(None);
        };
        let tick = crate::TICK;
        let scenario = record(Sampler::system(), self.readings, tick.as_millis() as u64, || {
            std::thread::sleep(tick);
        });
        std::fs::write(path, scenario.to_json().map_err(CliError::app)?)?;
        Ok(Some(format!("wrote {} readings to {}", self.readings, path.display())))
    }

    pub fn sampler(&self) -> Result<Option<Sampler>, CliError> {
        let Some(path) = &self.scenario else {
            return Ok(None);
        };
        let scenario = Scenario::parse(&std::fs::read_to_string(path)?).map_err(CliError::app)?;
        Ok(Some(Sampler::Scenario {
            scenario: Arc::new(scenario),
            tick: 0,
            tick_ms: crate::TICK.as_millis() as u64,
        }))
    }
}

/// `readings` readings of `sampler`, `tick_ms` apart, as a scenario that replays them; `wait` is how a reading
/// waits for the next (a sleep live, nothing in tests).
pub fn record(mut sampler: Sampler, readings: usize, tick_ms: u64, wait: impl Fn()) -> Scenario<Sample> {
    let mut steps = Vec::with_capacity(readings);
    for index in 0..readings {
        if index > 0 {
            wait();
        }
        let (sample, next) = sampler.read();
        steps.push(Step {
            at_ms: index as u64 * tick_ms,
            value: sample,
        });
        sampler = next;
    }
    Scenario::new("the dashboard's machine readings", steps)
}
