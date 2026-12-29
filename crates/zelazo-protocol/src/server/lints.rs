use zelazo_app::App;
use zelazo_test::{DesignRules, LintGroup, LintLevel};

use super::Server;
use crate::{
    rpc::RpcError,
    schema::{LintDto, LintsParams, LintsResult},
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
}
