use serde::{Deserialize, Serialize};

use crate::diagnostic::{Code, Diagnostic};
use crate::key::WindowId;
use crate::node::{Node, TextContent};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("the document has no numeric \"format\" field")]
    MissingFormat,
    #[error("document format {found} is not supported, this build reads format {supported}")]
    UnsupportedFormat { found: u64, supported: u32 },
    #[error("the document does not match the schema: {0}")]
    Malformed(#[from] serde_json::Error),
}

impl From<&FormatError> for Diagnostic {
    fn from(error: &FormatError) -> Self {
        let code = match error {
            FormatError::UnsupportedFormat { .. } | FormatError::MissingFormat => Code::UnsupportedFormat,
            FormatError::Malformed(_) => Code::MalformedDocument,
        };
        Self::new(code, error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub id: WindowId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<TextContent>,
    pub root: Node,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub format: u32,
    pub windows: Vec<Window>,
}

impl Document {
    pub fn new(windows: Vec<Window>) -> Self {
        Self {
            format: FORMAT_VERSION,
            windows,
        }
    }

    pub fn single(root: Node) -> Self {
        Self::new(vec![Window {
            id: WindowId::MAIN,
            title: None,
            root,
        }])
    }

    pub fn to_json(&self) -> Result<String, FormatError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// The version is checked before the schema so that a newer file reports its version, not an unknown field.
    pub fn from_json(text: &str) -> Result<Self, FormatError> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        let found = value
            .get("format")
            .and_then(serde_json::Value::as_u64)
            .ok_or(FormatError::MissingFormat)?;
        if found != u64::from(FORMAT_VERSION) {
            return Err(FormatError::UnsupportedFormat {
                found,
                supported: FORMAT_VERSION,
            });
        }
        Ok(serde_json::from_value(value)?)
    }

    pub fn window(&self, id: WindowId) -> Option<&Window> {
        self.windows.iter().find(|window| window.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Document {
        Document::single(Node::container("root").child(Node::text("hello", "Hello")))
    }

    #[test]
    fn round_trips_and_carries_the_format_version() {
        let json = doc().to_json().unwrap();
        assert!(json.contains("\"format\": 1"), "{json}");
        assert_eq!(Document::from_json(&json).unwrap(), doc());
    }

    #[test]
    fn newer_format_reports_its_version_even_with_unknown_fields() {
        let error = Document::from_json("{\"format\": 2, \"windows\": [], \"extra\": true}").unwrap_err();
        assert!(
            matches!(error, FormatError::UnsupportedFormat { found: 2, supported: 1 }),
            "{error}"
        );
        assert_eq!(Diagnostic::from(&error).code, Code::UnsupportedFormat);
    }

    #[test]
    fn missing_format_and_garbage_are_distinct_errors() {
        assert!(matches!(
            Document::from_json("{\"windows\": []}"),
            Err(FormatError::MissingFormat)
        ));
        let error = Document::from_json("{not json").unwrap_err();
        assert!(matches!(error, FormatError::Malformed(_)));
        assert_eq!(Diagnostic::from(&error).code, Code::MalformedDocument);
    }

    #[test]
    fn unknown_fields_in_version_one_are_rejected() {
        let error = Document::from_json("{\"format\": 1, \"windows\": [], \"typo\": 1}").unwrap_err();
        assert!(error.to_string().contains("typo"), "{error}");
    }

    #[test]
    fn window_lookup_by_id() {
        assert!(doc().window(WindowId::MAIN).is_some());
        assert!(doc().window(WindowId(9)).is_none());
    }
}
