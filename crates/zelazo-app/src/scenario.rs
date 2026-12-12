//! Mock mode (decision 13): what a service answers over time, as a versioned JSON file an application replays in
//! place of the real service on the application's clock, so a mocked run is the same every time. Recording is the
//! other direction: the readings of the live service, written in the same format.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const SCENARIO_FORMAT: u32 = 1;

/// One answer of the service and when it starts to hold, in milliseconds from the start of the scenario.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step<T> {
    pub at_ms: u64,
    pub value: T,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario<T> {
    pub format: u32,
    /// What the scenario stands in for, for whoever reads the file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub service: String,
    /// Start again from the first step after the last, as a live service keeps answering; the last step holds as
    /// long as the one before it did, so readings keep their rhythm.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat: bool,
    pub steps: Vec<Step<T>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ScenarioError {
    #[error("the scenario is not valid JSON of its kind: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("scenario format {0} is unknown, this build reads format {SCENARIO_FORMAT}")]
    Format(u32),
    #[error("a scenario needs at least one step")]
    Empty,
    #[error("step {0} starts before the step ahead of it")]
    Order(usize),
}

impl<T> Scenario<T> {
    pub fn new(service: impl Into<String>, steps: Vec<Step<T>>) -> Self {
        Self {
            format: SCENARIO_FORMAT,
            service: service.into(),
            repeat: false,
            steps,
        }
    }

    /// The answer holding at `elapsed_ms`: the last step that started by then (the first before it starts).
    pub fn at(&self, elapsed_ms: u64) -> Option<&T> {
        let last = self.steps.last()?.at_ms;
        let rhythm = match self.steps.len() {
            0 | 1 => 1,
            n => self
                .steps
                .get(n - 2)
                .map_or(1, |before| last.saturating_sub(before.at_ms).max(1)),
        };
        let length = last.saturating_add(rhythm);
        let elapsed = if self.repeat { elapsed_ms % length } else { elapsed_ms };
        let index = self
            .steps
            .partition_point(|step| step.at_ms <= elapsed)
            .saturating_sub(1);
        self.steps.get(index).map(|step| &step.value)
    }
}

impl<T: DeserializeOwned> Scenario<T> {
    pub fn parse(text: &str) -> Result<Self, ScenarioError> {
        let scenario: Self = serde_json::from_str(text)?;
        if scenario.format != SCENARIO_FORMAT {
            return Err(ScenarioError::Format(scenario.format));
        }
        if scenario.steps.is_empty() {
            return Err(ScenarioError::Empty);
        }
        if let Some(index) = scenario.steps.windows(2).position(|pair| match pair {
            [a, b] => b.at_ms < a.at_ms,
            _ => false,
        }) {
            return Err(ScenarioError::Order(index + 1));
        }
        Ok(scenario)
    }
}

impl<T: Serialize> Scenario<T> {
    pub fn to_json(&self) -> Result<String, ScenarioError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_hold_until_the_next_and_a_repeating_scenario_wraps() {
        let mut scenario = Scenario::new(
            "a counter",
            vec![
                Step { at_ms: 0, value: 1 },
                Step { at_ms: 100, value: 2 },
                Step { at_ms: 250, value: 3 },
            ],
        );
        assert_eq!(
            [0, 99, 100, 249, 250, 9999].map(|ms| scenario.at(ms).copied()),
            [1, 1, 2, 2, 3, 3].map(Some)
        );
        scenario.repeat = true;
        assert_eq!(
            scenario.at(251),
            Some(&3),
            "the last step holds as long as the one before it"
        );
        assert_eq!(scenario.at(399), Some(&3));
        assert_eq!(scenario.at(400), Some(&1), "then it starts over");
        assert_eq!(scenario.at(500), Some(&2));
        let text = scenario.to_json().unwrap();
        assert_eq!(Scenario::<i32>::parse(&text).unwrap(), scenario);
    }

    #[test]
    fn unknown_fields_formats_and_out_of_order_steps_are_refused() {
        let parse = |text: &str| {
            Scenario::<i32>::parse(text)
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        assert!(parse(r#"{"format":1,"steps":[{"at_ms":0,"value":1}],"speed":2}"#).is_err());
        assert!(
            parse(r#"{"format":2,"steps":[{"at_ms":0,"value":1}]}"#)
                .unwrap_err()
                .contains("format 2")
        );
        assert!(
            parse(r#"{"format":1,"steps":[]}"#)
                .unwrap_err()
                .contains("at least one")
        );
        let backwards = r#"{"format":1,"steps":[{"at_ms":5,"value":1},{"at_ms":1,"value":2}]}"#;
        assert!(parse(backwards).unwrap_err().contains("step 1"));
    }
}
