//! `--ask ENDPOINT METHOD [JSON]...`: the application's own binary as the client of a running one, so that a person or
//! an agent at a shell needs no other tool to talk to it.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use zelazo_protocol::{Client, ClientError, Endpoint};

use super::CliError;

/// How long an application may take to open its endpoint.
const STARTING: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_millis(20);

/// What `--ask` asks for: requests in order over one connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskRequest {
    pub endpoint: Endpoint,
    pub calls: Vec<(String, Value)>,
}

impl AskRequest {
    /// `rest` is everything after the endpoint: method names, each perhaps followed by its parameters, which start
    /// with a brace as no method does.
    pub(super) fn parse(endpoint: Endpoint, rest: impl Iterator<Item = String>) -> Result<Self, CliError> {
        let mut calls: Vec<(String, Value)> = Vec::new();
        for word in rest {
            if !word.trim_start().starts_with('{') {
                calls.push((word, json!({})));
                continue;
            }
            let params =
                serde_json::from_str(&word).map_err(|error| CliError::Usage(format!("--ask: {word}: {error}")))?;
            match calls.last_mut() {
                Some((_, slot)) => *slot = params,
                None => return Err(CliError::Usage(format!("--ask: {word} stands before any method"))),
            }
        }
        if calls.is_empty() {
            return Err(CliError::Usage(
                "--ask ENDPOINT needs a method, such as `hello` or `tree '{\"outline\": true}'`".to_owned(),
            ));
        }
        Ok(Self { endpoint, calls })
    }
}

/// Asks a running application and gives its answers as text; the first refusal ends it with what was answered before.
pub fn ask(request: &AskRequest) -> Result<String, CliError> {
    let mut client = connect(&request.endpoint).map_err(CliError::app)?;
    let mut answers = Vec::with_capacity(request.calls.len());
    for (method, params) in &request.calls {
        match client.call(method, params) {
            Ok(answer) => answers.push(readable(answer)),
            Err(error) => {
                answers.push(error.to_string());
                return Err(CliError::App(answers.join("\n")));
            }
        }
    }
    Ok(answers.join("\n"))
}

/// Connects, trying again for a moment: a script starts an application and asks it at once.
fn connect(endpoint: &Endpoint) -> Result<Client, ClientError> {
    let started = Instant::now();
    loop {
        match Client::connect(endpoint) {
            Err(ClientError::Connect { .. }) if started.elapsed() < STARTING => std::thread::sleep(RETRY),
            result => return result,
        }
    }
}

/// The `lines` of an answer (`tree` with `outline`, `diff`) as lines and whatever else it says as JSON after them; a
/// list (`log`, `diagnostics`) an item a line.
fn readable(mut answer: Value) -> String {
    if let Value::Array(items) = &answer
        && !items.is_empty()
    {
        let items: Vec<String> = items.iter().map(ToString::to_string).collect();
        return items.join("\n");
    }
    let Some(Value::Array(lines)) = answer.as_object_mut().and_then(|answer| answer.remove("lines")) else {
        return answer.to_string();
    };
    let mut text: Vec<String> = lines
        .iter()
        .map(|line| line.as_str().map_or_else(|| line.to_string(), str::to_owned))
        .collect();
    // `diff` says every change twice, typed and in the sentences above.
    if let Some(answer) = answer.as_object_mut() {
        answer.remove("changes");
    }
    let nothing = |value: &Value| matches!(value, Value::Bool(false)) || value.as_array().is_some_and(Vec::is_empty);
    let more = answer
        .as_object()
        .is_some_and(|answer| answer.values().any(|value| !nothing(value)));
    if more || text.is_empty() {
        text.push(answer.to_string());
    }
    text.join("\n")
}
