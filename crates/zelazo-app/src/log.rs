use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zelazo_ir::{EventKind, NodeKey};

pub const LOG_FORMAT: u32 = 1;

/// `1` keeps the message log of a window, `0` drops it even with a control socket.
pub const MESSAGE_LOG_ENV: &str = "ZELAZO_MESSAGE_LOG";

/// Whether a window keeps its message log: when something can ask for it (`debugged`, a control socket) unless
/// [`MESSAGE_LOG_ENV`] says otherwise. A test harness always keeps it.
pub fn message_log_wanted(debugged: bool) -> bool {
    match std::env::var(MESSAGE_LOG_ENV).as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => debugged,
    }
}

/// Why a message entered `update`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Event {
        key: NodeKey,
        event: EventKind,
    },
    Task,
    Direct,
    /// A timer the application set with `Task::after` came due.
    Timer,
    /// A thread of the application sent it through `Inbox`.
    Inbox,
}

impl std::fmt::Display for Source {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Event { key, event } => return write!(out, "{event:?} of `{key}`"),
            Self::Task => "the answer of a task",
            Self::Direct => "sent directly",
            Self::Timer => "a timer",
            Self::Inbox => "a thread's `Inbox`",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEntry<Msg> {
    pub seq: u64,
    pub time_ms: u64,
    pub source: Source,
    pub msg: Msg,
}

/// A node changed from outside the application (`set` over the protocol). A replay does not apply it: the log
/// keeps it so that a replay showing something else can be explained.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveChange {
    /// How many messages the log held when it was made.
    pub after: u64,
    pub time_ms: u64,
    pub change: Live,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum Live {
    /// A JSON merge patch of the node's own fields.
    Patch { key: NodeKey, patch: serde_json::Value },
    /// The changes of one node taken back, or of every node without a key.
    Reset { key: Option<NodeKey> },
}

/// Every message the application received, with the clock at that moment. Feeding it to a fresh application
/// reproduces its state exactly, because `update` is the only thing that changes state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageLog<Msg> {
    pub format: u32,
    pub entries: Vec<LogEntry<Msg>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live: Vec<LiveChange>,
}

impl<Msg> Default for MessageLog<Msg> {
    fn default() -> Self {
        Self {
            format: LOG_FORMAT,
            entries: Vec::new(),
            live: Vec::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("the log has no numeric \"format\" field")]
    MissingFormat,
    #[error("log format {found} is not supported, this build reads format {supported}")]
    UnsupportedFormat { found: u64, supported: u32 },
    #[error("the log does not match the schema of this application's messages: {0}")]
    Malformed(#[from] serde_json::Error),
}

impl<Msg> MessageLog<Msg> {
    pub fn push(&mut self, time_ms: u64, source: Source, msg: Msg) {
        let seq = self.entries.len() as u64;
        self.entries.push(LogEntry {
            seq,
            time_ms,
            source,
            msg,
        });
    }

    pub fn push_live(&mut self, time_ms: u64, change: Live) {
        let after = self.entries.len() as u64;
        self.live.push(LiveChange { after, time_ms, change });
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn messages(&self) -> impl Iterator<Item = &Msg> {
        self.entries.iter().map(|entry| &entry.msg)
    }
}

impl<Msg: Serialize> MessageLog<Msg> {
    pub fn to_json(&self) -> Result<String, LogError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

impl<Msg: DeserializeOwned> MessageLog<Msg> {
    /// The version is checked before the messages so that a newer log reports its version, not an unknown field.
    pub fn from_json(text: &str) -> Result<Self, LogError> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        let found = value
            .get("format")
            .and_then(serde_json::Value::as_u64)
            .ok_or(LogError::MissingFormat)?;
        if found != u64::from(LOG_FORMAT) {
            return Err(LogError::UnsupportedFormat {
                found,
                supported: LOG_FORMAT,
            });
        }
        Ok(serde_json::from_value(value)?)
    }
}

/// The `Debug` text of a message, cut with `...` after `most` chars: a pasted text may be hundreds of megabytes long.
pub fn debug_up_to(msg: &impl std::fmt::Debug, most: usize) -> String {
    struct Limited {
        text: String,
        room: usize,
    }
    impl std::fmt::Write for Limited {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            for char in text.chars() {
                self.room = self.room.checked_sub(1).ok_or(std::fmt::Error)?;
                self.text.push(char);
            }
            Ok(())
        }
    }
    let mut shown = Limited {
        text: String::new(),
        room: most,
    };
    if std::fmt::Write::write_fmt(&mut shown, format_args!("{msg:?}")).is_err() {
        shown.text.push_str("...");
    }
    shown.text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    enum Msg {
        Inc,
        Set(i32),
    }

    #[test]
    fn entries_get_consecutive_sequence_numbers() {
        let mut log = MessageLog::default();
        log.push(0, Source::Direct, Msg::Inc);
        log.push(16, Source::Task, Msg::Set(3));
        assert_eq!(log.entries.iter().map(|e| e.seq).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(log.messages().collect::<Vec<_>>(), [&Msg::Inc, &Msg::Set(3)]);
    }

    #[test]
    fn json_round_trips_with_the_format_version() {
        let mut log = MessageLog::default();
        log.push(
            5,
            Source::Event {
                key: NodeKey::new("save"),
                event: EventKind::Press,
            },
            Msg::Set(1),
        );
        let json = log.to_json().unwrap();
        assert!(json.contains("\"format\": 1"), "{json}");
        assert_eq!(MessageLog::<Msg>::from_json(&json).unwrap(), log);
    }

    #[test]
    fn newer_formats_and_foreign_messages_are_distinct_errors() {
        let newer = MessageLog::<Msg>::from_json("{\"format\": 2, \"entries\": [], \"extra\": 1}").unwrap_err();
        assert!(matches!(newer, LogError::UnsupportedFormat { found: 2, supported: 1 }));
        assert!(matches!(
            MessageLog::<Msg>::from_json("{\"entries\": []}"),
            Err(LogError::MissingFormat)
        ));
        let foreign = "{\"format\": 1, \"entries\": [{\"seq\": 0, \"time_ms\": 0, \"source\": \"direct\", \"msg\": \"Unknown\"}]}";
        assert!(matches!(
            MessageLog::<Msg>::from_json(foreign),
            Err(LogError::Malformed(_))
        ));
    }

    #[test]
    fn a_long_message_is_cut_and_a_short_one_whole() {
        assert_eq!(debug_up_to(&Some("żółw"), 12), "Some(\"żółw\")");
        assert_eq!(debug_up_to(&Some("żółw"), 11), "Some(\"żółw\"...");
        assert_eq!(debug_up_to(&"x".repeat(1000), 4), "\"xxx...");
    }
}
