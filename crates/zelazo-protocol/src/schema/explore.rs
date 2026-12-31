use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use zelazo_test::{DesignFor, Problem};

use super::SelectorDto;

/// `explore`: the explorer of `zelazo_test` over the running application; see `Explore` for each field.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExploreParams {
    pub seed: u64,
    /// 300 when not given.
    pub steps: Option<usize>,
    pub deny: Vec<SelectorDto>,
    pub only: Vec<SelectorDto>,
    /// Values to type into the field of a key.
    pub texts: BTreeMap<String, Vec<String>>,
    /// Built-in themes a step may switch to (`dark`, `light`, `neon`); dark and light when not given.
    pub themes: Option<Vec<String>>,
    pub blind_percent: Option<u32>,
    pub keep_going: bool,
    /// Warn of what is hard to read or to press on the screens the run comes to (`Explore::design`).
    pub design: Option<DesignFor>,
    /// Look at every new screen also with larger text, in a smaller window and with longer texts (`Explore::fit`).
    pub fit: bool,
    /// Required by an application that said it works on live data (`Server::with_live_data`).
    pub live: bool,
    pub allow_unmarked: bool,
    pub step_ms: u64,
    pub max_seconds: Option<u64>,
    /// A directory for `report.md`, `steps.jsonl` and the evidence of the first error.
    pub report: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExploreResult {
    pub passed: bool,
    pub steps: usize,
    pub screens: usize,
    /// Controls seen and how many of them an action landed on.
    pub controls: usize,
    pub hit: usize,
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    /// The first controls never hit, at most 50.
    pub never_hit: Vec<String>,
    /// The steps before the first error, oldest first, at most 15.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last_steps: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
}
