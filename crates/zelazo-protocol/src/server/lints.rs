//! What to look at first when a screen is hard to use or slow.

use zelazo_app::App;
use zelazo_test::{DesignRules, LintGroup, LintLevel};

use super::Server;
use crate::{
    rpc::RpcError,
    schema::{LintDto, LintsParams, LintsResult, SlowFramesParams, SlowFramesResult},
};

impl<A: App> Server<A> {
    pub(super) fn lints(&mut self, params: &LintsParams) -> Result<LintsResult, RpcError> {
        let mut rules = DesignRules::from(params.rules);
        rules.advice = params.advice;
        let groups = LintGroup::of(self.harness.design_lints(&rules)?);
        Ok(LintsResult {
            faults: groups
                .iter()
                .filter(|group| group.lint.level() == LintLevel::Fault)
                .count(),
            lints: groups.into_iter().map(LintDto::from).collect(),
        })
    }

    pub(super) fn slow_frames(&mut self, params: SlowFramesParams) -> SlowFramesResult {
        if let Some(budget_us) = params.budget_us() {
            self.harness.set_frame_budget_us(budget_us);
        }
        if params.anew {
            self.harness.take_slow_frames();
        }
        let found = self.harness.slow_frames().clone();
        SlowFramesResult {
            lines: found.slowest.iter().map(ToString::to_string).collect(),
            found,
        }
    }
}
