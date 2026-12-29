use std::path::Path;

use serde_json::json;
use zelazo_app::App;
use zelazo_ir::NodeKey;
use zelazo_test::{Explore, ExploreReport, Selector};
use zelazo_theme::{Builtin, Theme};

use super::Server;
use crate::{
    rpc::RpcError,
    schema::{ExploreParams, ExploreResult},
};

/// What the application checks of its own state after every step of `explore`; each line is an error.
pub type ExploreCheck<A> = Box<dyn FnMut(&A) -> Vec<String>>;

impl<A: App> Server<A> {
    /// Says that the application works on live data (real services, a real device): `explore` then refuses to run
    /// unless the request says `live: true`, which brings the explorer's care for live data.
    #[must_use]
    pub fn with_live_data(mut self) -> Self {
        self.live_data = true;
        self
    }

    /// What `explore` checks of the application's state after every step: a service that answered with an error, a
    /// count that disagrees with its list.
    #[must_use]
    pub fn with_explore_check(mut self, check: impl FnMut(&A) -> Vec<String> + 'static) -> Self {
        self.explore_check = Some(Box::new(check));
        self
    }

    pub(super) fn explore(&mut self, params: ExploreParams) -> Result<ExploreResult, RpcError> {
        if self.live_data && !params.live {
            return Err(RpcError::invalid_params(
                "this application works on live data: explore needs live: true, which leaves unmarked controls that \
                 look destructive alone",
            )
            .with_data(json!({"kind": "live_data"})));
        }
        let plan = plan(&params)?;
        let report = match self.explore_check.as_mut() {
            Some(check) => self.harness.explore_checked(&plan, |app| check(app))?,
            None => self.harness.explore(&plan)?,
        };
        if let Some(dir) = &params.report {
            report.write(Path::new(dir))?;
        }
        Ok(result(&report, params.report))
    }
}

fn plan(params: &ExploreParams) -> Result<Explore, RpcError> {
    let mut plan = Explore::new(params.seed);
    plan.steps = params.steps.unwrap_or(plan.steps);
    plan.deny = params.deny.iter().cloned().map(Selector::from).collect();
    plan.only = params.only.iter().cloned().map(Selector::from).collect();
    plan.texts = params
        .texts
        .iter()
        .map(|(key, values)| (NodeKey::new(key), values.clone()))
        .collect();
    if let Some(names) = &params.themes {
        let themes = names
            .iter()
            .map(|name| name.parse::<Builtin>().map(Theme::builtin))
            .collect::<Result<_, _>>()
            .map_err(|error| RpcError::invalid_params(error.to_string()))?;
        plan.themes = Some(themes);
    }
    plan.blind_percent = params.blind_percent.unwrap_or(plan.blind_percent).min(100);
    plan.keep_going = params.keep_going;
    plan.design = params.design.map(Into::into);
    plan.fit = params.fit;
    plan.live = params.live;
    plan.allow_unmarked = params.allow_unmarked;
    plan.step_ms = params.step_ms;
    plan.max_seconds = params.max_seconds;
    Ok(plan)
}

fn result(report: &ExploreReport, written: Option<String>) -> ExploreResult {
    let last_steps = report
        .errors()
        .next()
        .and_then(|error| error.step)
        .map_or_default(|step| {
            let first = (step + 1).saturating_sub(15);
            report
                .steps
                .get(first..=step)
                .unwrap_or_default()
                .iter()
                .filter_map(|done| serde_json::to_value(done).ok())
                .collect()
        });
    ExploreResult {
        passed: report.passed(),
        steps: report.steps.len(),
        screens: report.screens,
        controls: report.hits.len(),
        hit: report.hits.values().filter(|&&count| count > 0).count(),
        errors: report.errors().cloned().collect(),
        warnings: report.warnings().cloned().collect(),
        never_hit: report
            .never_hit()
            .into_iter()
            .take(50)
            .map(std::string::ToString::to_string)
            .collect(),
        last_steps,
        report: written,
    }
}
