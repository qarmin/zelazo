use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::key::NodePath;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Build,
    Validate,
    Theme,
    State,
    Layout,
    Paint,
    Render,
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

macro_rules! codes {
    ($($variant:ident => ($text:literal, $step:ident, $severity:ident, $summary:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[non_exhaustive]
        pub enum Code {
            $(#[serde(rename = $text)] $variant,)+
        }

        impl Code {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            pub const fn step(self) -> Step {
                match self {
                    $(Self::$variant => Step::$step,)+
                }
            }

            pub const fn default_severity(self) -> Severity {
                match self {
                    $(Self::$variant => Severity::$severity,)+
                }
            }

            pub const fn summary(self) -> &'static str {
                match self {
                    $(Self::$variant => $summary,)+
                }
            }
        }
    };
}

codes! {
    UnsupportedFormat => ("E-FMT-001", Build, Error, "the document format version is not supported"),
    MalformedDocument => ("E-FMT-002", Build, Error, "the document is not valid JSON for this schema"),
    InvalidKey => ("E-IR-001", Validate, Error, "a node key is empty, too long or uses forbidden characters"),
    DuplicateKey => ("E-IR-002", Validate, Error, "two nodes of one window share a key"),
    DuplicateWindow => ("E-IR-003", Validate, Error, "two windows share an id"),
    NoWindows => ("E-IR-004", Validate, Error, "the document has no windows"),
    LeafHasChildren => ("E-IR-005", Validate, Error, "a text, image, video or canvas node has children"),
    TreeTooDeep => ("E-IR-006", Validate, Error, "the tree is nested deeper than the supported limit"),
    NonFiniteNumber => ("E-IR-007", Validate, Error, "a layout or value number is NaN or infinite"),
    OutOfRange => ("E-IR-008", Validate, Error, "a number is outside the range its field allows"),
    MalformedTheme => ("E-THEME-001", Theme, Error, "the theme file is not valid TOML for this schema"),
    UnsupportedThemeFormat => ("E-THEME-002", Theme, Error, "the theme format version is not supported"),
    InvalidColor => ("E-THEME-003", Theme, Error, "a color value is not #rgb, #rrggbb or #rrggbbaa"),
    UnknownToken => ("E-THEME-004", Theme, Error, "a token is not defined by the theme"),
    AliasCycle => ("E-THEME-005", Theme, Error, "color aliases refer to each other in a cycle"),
    UnknownAlias => ("E-THEME-006", Theme, Error, "a color alias points at a color the theme does not define"),
    MissingRequiredToken => ("E-THEME-007", Theme, Error, "the theme does not define a token every widget needs"),
    InvalidTokenName => ("E-THEME-008", Theme, Error, "a token name is malformed or has an unknown category"),
    WrongTokenCategory => ("E-THEME-009", Theme, Error, "a token of one category is used where another is needed"),
    LowContrast => ("W-THEME-010", Theme, Warning, "a text and background color pair is below the WCAG contrast ratio"),
    InvalidNumber => ("E-THEME-011", Theme, Error, "a theme number is negative, NaN or infinite"),
    ThemeFileUnreadable => ("E-THEME-012", Theme, Error, "a theme file, or a file it extends, cannot be read"),
    ThemeExtendsCycle => ("E-THEME-013", Theme, Error, "theme files extend each other in a cycle"),
    UnknownSubtreeTheme => ("W-THEME-014", Theme, Warning, "a subtree names a theme no view registered"),
    StaleStateColor => ("W-THEME-015", Theme, Warning, "a theme overrides a color but keeps the base theme's hover, pressed, selected or disabled color of it"),
    LayoutFailed => ("E-LAYOUT-001", Layout, Error, "the layout engine could not lay out the tree"),
    InvalidViewport => ("E-LAYOUT-002", Layout, Error, "the viewport is empty, negative or not finite"),
    ContentOverflows => ("W-LAYOUT-003", Layout, Warning, "children extend beyond a box that neither clips nor scrolls"),
    ZeroSizedMedia => ("W-LAYOUT-004", Layout, Warning, "an image, video or canvas has no size"),
    LayoutMismatch => ("E-PAINT-001", Paint, Error, "the layout does not belong to the tree that is being painted"),
    MissingAsset => ("W-RENDER-001", Render, Warning, "an image, video frame or canvas has no content to draw"),
    GlyphUnavailable => ("W-RENDER-002", Render, Warning, "a glyph of the shaped text could not be drawn"),
    ListensWithoutHandler => ("W-APP-001", Validate, Warning, "a node listens for an event but the view gives it no message for it"),
    EventNeverComes => ("W-APP-002", Validate, Warning, "a handler is attached to an event the node never produces, by its role or because it does not scroll"),
    OverrideRejected => ("W-APP-004", Validate, Warning, "a change set on a node from outside no longer fits the node"),
    TaskPanicked => ("E-APP-003", State, Error, "a background task panicked, its result was dropped"),
    StaleMemory => ("E-APP-005", State, Error, "an answer kept from the last frame differs from the one computed from scratch"),
    UnknownFocusKey => ("W-APP-006", State, Warning, "Task::focus names a key no node of the view has"),
    KeptViewChanged => ("W-APP-007", State, Warning, "an update said the view stays (Task::keep_view) but the view built after it differs"),
    UnsafeUrl => ("W-APP-008", State, Warning, "Task::open_url was given an address that is not http, https or mailto"),
    StaleMemo => ("W-APP-009", State, Warning, "a subtree ViewCx::memo kept would be built otherwise now: its deps miss something it shows"),
    ViewNotRepeatable => ("W-APP-010", State, Warning, "the view built twice in a row from the same state differs"),
    FieldTooLong => ("W-APP-011", State, Warning, "a text put in a plain text field would make it too long to lay out, so the field stays as it was"),
    RepaintMismatch => ("E-RENDER-003", Render, Error, "repainting only the damaged regions gave different pixels than a full render"),
    MissingGlyph => ("W-RENDER-004", Render, Warning, "the fonts have no glyph for a character of the text, a box is drawn instead"),
    UntintedMask => ("W-RENDER-005", Render, Warning, "an image of one color that is there to be tinted is drawn as a picture, so it stays white"),
    RendererReplaced => ("W-RENDER-006", Render, Warning, "what drew the window failed, and another renderer or a new device draws it from now on"),
    MissingName => ("W-A11Y-001", Validate, Warning, "an interactive node has no accessible name"),
    MissingChecked => ("W-A11Y-002", Validate, Warning, "a checkbox, radio button or switch does not declare its checked state"),
    MissingValue => ("W-A11Y-003", Validate, Warning, "a slider or progress bar does not declare its value"),
    RoleOutOfPlace => ("W-A11Y-004", Validate, Warning, "a list item, row, cell, tab, menu or tree item is outside of what holds such items"),
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DataValue {
    Int(i64),
    Float(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub code: Code,
    pub step: Step,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<Box<NodePath>>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub data: BTreeMap<String, DataValue>,
}

impl Diagnostic {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            step: code.step(),
            severity: code.default_severity(),
            node: None,
            message: message.into(),
            hint: None,
            data: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn at(mut self, path: &NodePath) -> Self {
        self.node = Some(Box::new(path.clone()));
        self
    }

    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: DataValue) -> Self {
        self.data.insert(name.into(), value);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)?;
        if let Some(node) = &self.node {
            write!(f, " (at {node})")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.0.push(diagnostic);
    }

    pub fn retain(&mut self, keep: impl FnMut(&Diagnostic) -> bool) {
        self.0.retain(keep);
    }

    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Diagnostic> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn worst(&self) -> Option<Severity> {
        self.0.iter().map(|diagnostic| diagnostic.severity).max()
    }

    pub fn has(&self, code: Code) -> bool {
        self.0.iter().any(|diagnostic| diagnostic.code == code)
    }

    /// Diagnostics a strict test must reject: at least `minimum` severe and not on the screen's allow list.
    pub fn failing(&self, minimum: Severity, allowed: &[Code]) -> Vec<&Diagnostic> {
        self.0
            .iter()
            .filter(|d| d.severity >= minimum && !allowed.contains(&d.code))
            .collect()
    }

    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.0
    }
}

impl<'a> IntoIterator for &'a Diagnostics {
    type Item = &'a Diagnostic;
    type IntoIter = std::slice::Iter<'a, Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for Diagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn a_diagnostic_stays_small_enough_to_be_returned_by_value() {
        assert!(
            std::mem::size_of::<Diagnostic>() < 128,
            "{}",
            std::mem::size_of::<Diagnostic>()
        );
    }

    #[test]
    fn code_strings_are_unique_and_follow_the_pattern() {
        let texts: HashSet<&str> = Code::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(texts.len(), Code::ALL.len());
        for text in texts {
            let mut parts = text.split('-');
            assert!(matches!(parts.next(), Some("E" | "W" | "I")), "{text}");
            assert!(
                parts
                    .next()
                    .is_some_and(|area| area.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
            );
            assert!(
                parts
                    .next()
                    .is_some_and(|number| number.len() == 3 && number.chars().all(|c| c.is_ascii_digit()))
            );
        }
    }

    #[test]
    fn severity_prefix_matches_default_severity() {
        for code in Code::ALL {
            let expected = match code.as_str().as_bytes().first() {
                Some(b'E') => Severity::Error,
                Some(b'W') => Severity::Warning,
                _ => Severity::Info,
            };
            assert_eq!(code.default_severity(), expected, "{code}");
        }
    }

    #[test]
    fn diagnostic_round_trips_with_stable_code_text() {
        let diagnostic = Diagnostic::new(Code::MissingName, "no name")
            .hint("call .named(..)")
            .with("role", DataValue::Text("text_input".into()))
            .with("depth", DataValue::Int(3));
        let json = serde_json::to_string(&diagnostic).unwrap();
        assert!(json.contains("\"code\":\"W-A11Y-001\""), "{json}");
        assert!(json.contains("\"step\":\"validate\""), "{json}");
        assert_eq!(serde_json::from_str::<Diagnostic>(&json).unwrap(), diagnostic);
    }

    #[test]
    fn failing_respects_severity_and_allow_list() {
        let mut all = Diagnostics::default();
        all.push(Diagnostic::new(Code::MissingName, "a"));
        all.push(Diagnostic::new(Code::MissingValue, "b"));
        all.push(Diagnostic::new(Code::DuplicateKey, "c"));
        assert_eq!(all.worst(), Some(Severity::Error));
        assert_eq!(all.failing(Severity::Warning, &[]).len(), 3);
        assert_eq!(all.failing(Severity::Warning, &[Code::MissingName]).len(), 2);
        assert_eq!(all.failing(Severity::Error, &[]).len(), 1);
        assert!(all.has(Code::MissingValue) && !all.has(Code::NoWindows));
    }
}
