use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    error::AppError,
    names::{slugify, stable_hash, validate_name},
};

pub const DEFAULT_IMPLEMENTATION: &str = "default";
const MAX_ID_CHARS: usize = 90;
const MAX_FIELD_CHARS: usize = 200;
const MAX_PROPERTIES: usize = 50;

/// Who declares to have sent a snapshot; nothing verifies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Ci,
    Manual,
    Agent,
}

/// One snapshot of a manifest: where its images are in the upload and what it is.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotSpec {
    pub dir: String,
    pub rev: Option<String>,
    pub tag: Option<String>,
    pub branch: Option<String>,
    pub implementation: Option<String>,
    pub author: Option<String>,
    pub source: Option<Source>,
    pub rev_date: Option<String>,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// Properties that are part of the snapshot's identity: the same revision sent with other modes (theme=dark,
    /// theme=light, anything the sender chooses) is a different snapshot. They are also listed in `properties`.
    #[serde(default)]
    pub modes: BTreeMap<String, String>,
}

/// A comparison a manifest asks for, by the `dir` of two of its snapshots.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonSpec {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: String,
    pub rev: String,
    pub implementation: String,
    /// False when the sender gave no revision and the server named it.
    pub has_commit: bool,
    pub tag: Option<String>,
    pub branch: Option<String>,
    pub author: Option<String>,
    pub source: Option<Source>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub rev_date: Option<OffsetDateTime>,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    #[serde(default)]
    pub modes: BTreeMap<String, String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When the snapshot sent before this one with the same key was stored, if this one replaced it.
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub replaced_at: Option<OffsetDateTime>,
    pub size_bytes: u64,
    pub screens: usize,
}

impl SnapshotMeta {
    /// The time that orders snapshots: the commit's date, else the moment it arrived.
    pub fn time(&self) -> OffsetDateTime {
        self.rev_date.unwrap_or(self.created_at)
    }

    /// What names it on a page: the tag, else the revision (shortened when it is a long hash).
    pub fn label(&self) -> String {
        match &self.tag {
            Some(tag) => tag.clone(),
            None => short_rev(&self.rev),
        }
    }
}

pub fn short_rev(rev: &str) -> String {
    let is_hash = rev.len() >= 20 && rev.chars().all(|c| c.is_ascii_hexdigit());
    if is_hash {
        rev.chars().take(10).collect()
    } else {
        rev.to_owned()
    }
}

/// The id of a snapshot: its revision, with the implementation in front unless it is the default one.
pub fn snapshot_id(implementation: &str, rev: &str) -> String {
    let rev_part = if validate_name("rev", rev).is_ok() && rev.len() <= MAX_ID_CHARS / 2 {
        rev.to_owned()
    } else {
        let slug: String = slugify(rev).chars().take(30).collect();
        format!("{}-{:08x}", slug.trim_matches('-'), stable_hash(rev) & 0xffff_ffff)
    };
    if implementation == DEFAULT_IMPLEMENTATION {
        rev_part
    } else {
        let implementation: String = slugify(implementation).chars().take(30).collect();
        format!("{implementation}--{rev_part}")
    }
}

/// The id of a snapshot with modes: the id without them, then one `--key-value` part per mode in key order.
pub fn snapshot_id_with_modes(implementation: &str, rev: &str, modes: &BTreeMap<String, String>) -> String {
    let mut id = snapshot_id(implementation, rev);
    for (key, value) in modes {
        let part: String = slugify(&format!("{key}-{value}")).chars().take(30).collect();
        id.push_str("--");
        id.push_str(part.trim_matches('-'));
    }
    id
}

pub fn parse_rev_date(text: &str) -> Result<OffsetDateTime, AppError> {
    OffsetDateTime::parse(text.trim(), &Rfc3339).map_err(|_| {
        AppError::BadRequest(format!(
            "invalid rev_date {text:?}, expected RFC 3339 like 2026-11-01T10:00:00+01:00"
        ))
    })
}

fn field(kind: &str, text: &Option<String>) -> Result<Option<String>, AppError> {
    let Some(text) = text.as_deref().map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if text.chars().count() > MAX_FIELD_CHARS {
        return Err(AppError::BadRequest(format!(
            "{kind} is longer than {MAX_FIELD_CHARS} characters"
        )));
    }
    Ok(Some(text.to_owned()))
}

impl SnapshotSpec {
    /// The metadata this spec describes; `screens`, `size_bytes` and the dates of storing come from the caller.
    pub fn into_meta(self, now: OffsetDateTime, size_bytes: u64, screens: usize) -> Result<SnapshotMeta, AppError> {
        let implementation =
            field("implementation", &self.implementation)?.unwrap_or_else(|| DEFAULT_IMPLEMENTATION.to_owned());
        let rev = field("rev", &self.rev)?;
        let has_commit = rev.is_some();
        let rev = rev.unwrap_or_else(|| {
            let stamp = now.format(&Rfc3339).unwrap_or_default();
            format!("manual-{}", slugify(&stamp))
        });
        let tag = field("tag", &self.tag)?;
        if let Some(tag) = &tag {
            validate_name("tag", tag)?;
        }
        if self.properties.len() > MAX_PROPERTIES
            || self
                .properties
                .iter()
                .any(|(key, value)| key.chars().count() > 100 || value.chars().count() > 1000)
        {
            return Err(AppError::BadRequest(format!(
                "at most {MAX_PROPERTIES} properties, keys up to 100 and values up to 1000 characters"
            )));
        }
        let mut properties = self.properties;
        for (key, value) in &self.modes {
            if key.trim().is_empty() || value.trim().is_empty() {
                return Err(AppError::BadRequest("a mode needs a key and a value".to_owned()));
            }
            properties.insert(key.clone(), value.clone());
        }
        Ok(SnapshotMeta {
            id: snapshot_id_with_modes(&implementation, &rev, &self.modes),
            rev,
            implementation,
            has_commit,
            tag,
            branch: field("branch", &self.branch)?,
            author: field("author", &self.author)?,
            source: self.source,
            rev_date: self.rev_date.as_deref().map(parse_rev_date).transpose()?,
            properties,
            modes: self.modes,
            created_at: now,
            replaced_at: None,
            size_bytes,
            screens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_is_the_revision_and_keeps_the_implementation_apart() {
        assert_eq!(snapshot_id(DEFAULT_IMPLEMENTATION, "abc123"), "abc123");
        assert_eq!(snapshot_id("egui", "abc123"), "egui--abc123");
    }

    #[test]
    fn modes_make_the_id_different_and_stay_properties() {
        let dark = BTreeMap::from([("theme".to_owned(), "dark".to_owned())]);
        let light = BTreeMap::from([("theme".to_owned(), "light".to_owned())]);
        assert_eq!(snapshot_id_with_modes("egui", "abc", &BTreeMap::new()), "egui--abc");
        assert_eq!(snapshot_id_with_modes("egui", "abc", &dark), "egui--abc--theme-dark");
        assert_ne!(
            snapshot_id_with_modes("egui", "abc", &dark),
            snapshot_id_with_modes("egui", "abc", &light)
        );
    }

    #[test]
    fn id_of_an_unusual_revision_is_a_valid_name_and_stable() {
        let id = snapshot_id(DEFAULT_IMPLEMENTATION, "feature/x y");
        validate_name("snapshot", &id).unwrap();
        assert_eq!(id, snapshot_id(DEFAULT_IMPLEMENTATION, "feature/x y"));
        assert_ne!(id, snapshot_id(DEFAULT_IMPLEMENTATION, "feature/x z"));
    }

    #[test]
    fn a_long_hash_is_shortened_on_pages_only() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(short_rev(hash), "0123456789");
        assert_eq!(short_rev("v1.2.0"), "v1.2.0");
    }
}
