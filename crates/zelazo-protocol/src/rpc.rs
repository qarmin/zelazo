use serde::Serialize;
use serde_json::{Value, json};
use zelazo_test::HarnessError;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const HARNESS_ERROR: i64 = -32000;
pub const NO_SUCH_NODE: i64 = -32001;
pub const DISPATCH_ERROR: i64 = -32002;
pub const NOT_A_TEXT_FIELD: i64 = -32003;
pub const RENDER_ERROR: i64 = -32004;
pub const NO_SUCH_SCREEN: i64 = -32005;
pub const COVERED: i64 = -32006;
pub const AMBIGUOUS: i64 = -32007;
pub const TIMEOUT: i64 = -32008;
pub const NO_WINDOW_FRAME: i64 = -32009;
/// The application does not come back from an update or a view, so the window answers nothing.
pub const WINDOW_BUSY: i64 = -32010;

/// A JSON-RPC 2.0 error object; `data.kind` names the failure for programs, `message` explains it to people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    #[must_use]
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message).with_data(json!({"kind": "invalid_params"}))
    }
}

impl From<HarnessError> for RpcError {
    fn from(error: HarnessError) -> Self {
        if let HarnessError::Ambiguous { keys, .. } = &error {
            let keys: Vec<&str> = keys.iter().map(zelazo_ir::NodeKey::as_str).collect();
            return Self::new(AMBIGUOUS, error.to_string()).with_data(json!({"kind": "ambiguous", "keys": keys}));
        }
        let (code, kind) = match &error {
            HarnessError::NoSuchNode(_) => (NO_SUCH_NODE, "no_such_node"),
            HarnessError::Covered { .. } => (COVERED, "covered"),
            HarnessError::Dispatch(_) => (DISPATCH_ERROR, "dispatch"),
            HarnessError::NotATextField(_) => (NOT_A_TEXT_FIELD, "not_a_text_field"),
            HarnessError::Render(_) => (RENDER_ERROR, "render"),
            HarnessError::Tray(_) => (INVALID_PARAMS, "tray"),
            HarnessError::Override(_) => (INVALID_PARAMS, "invalid_patch"),
            HarnessError::NoKeptFrame { .. } => (INVALID_PARAMS, "no_kept_frame"),
            _ => (HARNESS_ERROR, "harness"),
        };
        Self::new(code, error.to_string()).with_data(json!({"kind": kind}))
    }
}

pub fn success(id: &Value, result: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn failure(id: &Value, error: &RpcError) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": error})
}

/// One line of JSON-RPC, a request or a batch of them; `Err` is the answer to one that is not JSON.
pub fn parse_line(line: &str) -> Result<Value, Value> {
    serde_json::from_str(line).map_err(|error| {
        failure(
            &Value::Null,
            &RpcError::new(PARSE_ERROR, format!("invalid JSON: {error}")),
        )
    })
}

/// The requests of a line: those of a batch, or the one it is.
pub fn requests(message: &Value) -> &[Value] {
    match message {
        Value::Array(batch) => batch,
        single => std::slice::from_ref(single),
    }
}

/// Answers a line with what `answer` says to each of its requests; `None` when they are all notifications.
pub fn answer_requests(message: &Value, answer: impl FnMut(&Value) -> Option<Value>) -> Option<Value> {
    let requests = requests(message);
    if requests.is_empty() {
        return Some(failure(&Value::Null, &RpcError::new(INVALID_REQUEST, "an empty batch")));
    }
    let mut answers: Vec<Value> = requests.iter().filter_map(answer).collect();
    if message.is_array() {
        (!answers.is_empty()).then_some(Value::Array(answers))
    } else {
        answers.pop()
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::DispatchError;
    use zelazo_ir::NodeKey;

    use super::*;

    #[test]
    fn harness_errors_map_to_distinct_codes_and_kinds() {
        let missing: RpcError = HarnessError::NoSuchNode("key \"x\"".into()).into();
        assert_eq!(
            (missing.code, missing.data),
            (NO_SUCH_NODE, Some(json!({"kind": "no_such_node"})))
        );
        let disabled: RpcError = HarnessError::Dispatch(DispatchError::Disabled(NodeKey::new("save"))).into();
        assert_eq!(disabled.code, DISPATCH_ERROR);
        assert!(disabled.message.contains("disabled"), "{}", disabled.message);
        let text: RpcError = HarnessError::NotATextField(NodeKey::new("a")).into();
        assert_eq!(text.code, NOT_A_TEXT_FIELD);
    }

    #[test]
    fn responses_follow_json_rpc_2_0() {
        let ok = success(&json!(7), &json!({"a": 1}));
        assert_eq!(ok, json!({"jsonrpc": "2.0", "id": 7, "result": {"a": 1}}));
        let bad = failure(&json!("x"), &RpcError::new(METHOD_NOT_FOUND, "no such method"));
        assert_eq!(bad["error"]["code"], json!(METHOD_NOT_FOUND));
        assert_eq!(bad["id"], json!("x"));
    }
}
