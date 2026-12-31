use serde::{Deserialize, Serialize};
use zelazo_test::{DesignFor, FitCase, LintGroup, LintLevel, Unfit};

/// `lints`: what a user cannot read or use on the screen as it is now (`Harness::design_lints`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LintsParams {
    pub rules: DesignFor,
    /// Tell of what is often meant too: a text that ends in an ellipsis, a scroll inside a scroll.
    pub advice: bool,
    /// Also what fits only as the screen is now: with larger text, in a smaller window, with longer texts.
    pub fit: bool,
}

impl Default for LintsParams {
    fn default() -> Self {
        Self {
            rules: DesignFor::Desktop,
            advice: false,
            fit: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LintsResult {
    /// How many of `lints` are faults; 0 is the pass condition.
    pub faults: usize,
    /// One entry per fault, however many rows of a list have it.
    pub lints: Vec<LintDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LintDto {
    pub level: LintLevel,
    pub message: String,
    /// What mends it most often.
    pub hint: &'static str,
    /// When it happens, for what the screen as it is now does not have (`fit`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case: Option<FitCase>,
    #[serde(flatten)]
    pub group: LintGroup,
}

impl From<LintGroup> for LintDto {
    fn from(group: LintGroup) -> Self {
        Self {
            level: group.lint.level(),
            message: group.lint.to_string(),
            hint: group.lint.hint(),
            case: None,
            group,
        }
    }
}

impl From<Unfit> for LintDto {
    fn from(found: Unfit) -> Self {
        Self {
            case: Some(found.case),
            ..Self::from(found.group)
        }
    }
}
