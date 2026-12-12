use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use zelazo_app::{App, MessageLog, Runtime};
use zelazo_test::Harness;

use crate::rpc::RpcError;
use crate::schema::ReplayResult;
use crate::server::Server;

type Record<A> = Box<dyn Fn(&Harness<A>) -> Result<Value, RpcError>>;
type Replay<A> = Box<dyn Fn(Value, &mut Runtime<A>) -> Result<ReplayResult, RpcError>>;

/// Typed access to the message log of one application: the messages must be serializable, which the protocol cannot
/// know in general.
pub struct ReplayHooks<A: App> {
    record: Record<A>,
    replay: Replay<A>,
}

impl<A: App> Server<A>
where
    A::Msg: Serialize + DeserializeOwned,
{
    /// Enables `record` (the log as JSON) and `replay` (a fresh application fed with a recorded log); `new_app` builds
    /// that fresh application.
    #[must_use]
    pub fn with_replay(mut self, new_app: impl Fn() -> A + 'static) -> Self {
        self.replay = Some(ReplayHooks {
            record: Box::new(|harness| {
                let text = harness
                    .runtime()
                    .log()
                    .to_json()
                    .map_err(|error| RpcError::invalid_params(error.to_string()))?;
                serde_json::from_str(&text).map_err(|error| RpcError::invalid_params(error.to_string()))
            }),
            replay: Box::new(move |log, runtime| {
                let log = MessageLog::<A::Msg>::from_json(&log.to_string()).map_err(|error| {
                    RpcError::invalid_params(error.to_string()).with_data(json!({"kind": "invalid_log"}))
                })?;
                runtime.replay_into(new_app(), &log);
                Ok(ReplayResult {
                    applied: runtime.log().len(),
                    skipped_live: log.live.len(),
                })
            }),
        });
        self
    }
}

impl<A: App> Server<A> {
    pub(crate) fn record(&self) -> Result<Value, RpcError> {
        let hooks = self.replay.as_ref().ok_or_else(not_enabled)?;
        (hooks.record)(&self.harness)
    }

    pub(crate) fn replay(&mut self, log: Value) -> Result<ReplayResult, RpcError> {
        let hooks = self.replay.as_ref().ok_or_else(not_enabled)?;
        // Into the harness the window set up: its render mode, scale, fonts, videos and counters stay.
        (hooks.replay)(log, self.harness.runtime_mut())
    }
}

fn not_enabled() -> RpcError {
    RpcError::invalid_params("this application did not enable log record and replay")
        .with_data(json!({"kind": "replay_not_enabled"}))
}
