use std::io::{self, BufRead, BufReader, Write};

use serde_json::{Value, json};

use crate::endpoint::{Endpoint, Stream};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("cannot reach {endpoint}: {source}")]
    Connect {
        endpoint: Endpoint,
        #[source]
        source: io::Error,
    },
    #[error("the control connection failed: {0}")]
    Connection(#[from] io::Error),
    #[error("the application closed the connection without an answer to {method}")]
    Closed { method: String },
    #[error("the answer to {method} is not JSON: {source}")]
    NotJson {
        method: String,
        #[source]
        source: serde_json::Error,
    },
    /// The application's refusal, as the protocol says it: `code`, `message` and `data`.
    #[error("{method}: {}", refusal(.error))]
    Refused { method: String, error: Value },
}

fn refusal(error: &Value) -> String {
    let message = error["message"].as_str().unwrap_or("refused without a message");
    match &error["data"] {
        Value::Null => format!("{message} ({})", error["code"]),
        data => format!("{message} ({}, {data})", error["code"]),
    }
}

/// The other end of `serve_socket` and of a window's `--control`: one request at a time, each answered in turn.
pub struct Client {
    reader: BufReader<Stream>,
    writer: Stream,
    last_id: u64,
}

impl Client {
    pub fn connect(endpoint: &Endpoint) -> Result<Self, ClientError> {
        let writer = endpoint.connect().map_err(|source| ClientError::Connect {
            endpoint: endpoint.clone(),
            source,
        })?;
        Ok(Self {
            reader: BufReader::new(writer.try_clone()?),
            writer,
            last_id: 0,
        })
    }

    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value, ClientError> {
        self.last_id += 1;
        let request = json!({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params});
        writeln!(self.writer, "{request}")?;
        self.writer.flush()?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(ClientError::Closed {
                method: method.to_owned(),
            });
        }
        let mut answer: Value = serde_json::from_str(&line).map_err(|source| ClientError::NotJson {
            method: method.to_owned(),
            source,
        })?;
        let mut part = |name: &str| answer.get_mut(name).map(Value::take);
        match part("error") {
            Some(error) => Err(ClientError::Refused {
                method: method.to_owned(),
                error,
            }),
            None => Ok(part("result").unwrap_or_default()),
        }
    }
}
