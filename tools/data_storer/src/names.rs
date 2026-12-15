use std::path::{Component, Path, PathBuf};

use crate::error::AppError;

const MAX_NAME_LEN: usize = 100;
const MAX_SLUG_LEN: usize = 60;

fn is_name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
}

pub fn validate_name(kind: &str, name: &str) -> Result<(), AppError> {
    let valid =
        !name.is_empty() && name.len() <= MAX_NAME_LEN && !name.starts_with('.') && name.chars().all(is_name_char);
    if valid {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "invalid {kind} name {name:?}: use 1-{MAX_NAME_LEN} characters from [A-Za-z0-9._-], not starting with a dot"
        )))
    }
}

const MAX_FILTERS: usize = 10;
const MAX_FILTER_TEXT: usize = 50;

/// Filters of a screen (`theme: dark`): the sender picks any keys, the page offers one select per key.
pub fn validate_filters(owner: &str, filters: &std::collections::BTreeMap<String, String>) -> Result<(), AppError> {
    let valid_text = |text: &str| {
        !text.is_empty()
            && text.len() <= MAX_FILTER_TEXT
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    let valid = filters.len() <= MAX_FILTERS && filters.iter().all(|(key, value)| valid_text(key) && valid_text(value));
    if valid {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "filters of {owner:?}: at most {MAX_FILTERS}, keys and values of 1-{MAX_FILTER_TEXT} characters of [A-Za-z0-9._-]"
        )))
    }
}

/// FNV-1a: stable across Rust versions, unlike `DefaultHasher`, because it ends up in names on disk.
pub fn stable_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for character in text.chars().map(|c| if is_name_char(c) { c } else { '-' }) {
        if !(character == '-' && slug.ends_with('-')) {
            slug.push(character);
        }
    }
    let slug: String = slug.chars().take(MAX_SLUG_LEN).collect();
    slug.trim_matches(|c| c == '-' || c == '.').to_owned()
}

const MAX_TAG_LEN: usize = 40;
const MAX_TAGS: usize = 20;

// Lowercased and deduplicated, so `APP` and `app` are one tag on the project list.
pub fn normalize_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Result<Vec<String>, AppError> {
    let mut normalized: Vec<String> = Vec::new();
    for tag in tags
        .into_iter()
        .map(|tag| tag.trim().to_lowercase())
        .filter(|tag| !tag.is_empty())
    {
        let valid = tag.len() <= MAX_TAG_LEN
            && tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !valid {
            return Err(AppError::BadRequest(format!(
                "invalid tag {tag:?}: use 1-{MAX_TAG_LEN} characters from [a-z0-9._-]"
            )));
        }
        if !normalized.contains(&tag) {
            normalized.push(tag);
        }
    }
    if normalized.len() > MAX_TAGS {
        return Err(AppError::BadRequest(format!("at most {MAX_TAGS} tags")));
    }
    Ok(normalized)
}

pub fn safe_relative_path(raw: &str) -> Result<PathBuf, AppError> {
    let mut safe = PathBuf::new();
    for component in Path::new(raw).components() {
        match component {
            Component::Normal(part) => safe.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::BadRequest(format!("unsafe file path {raw:?}")));
            }
        }
    }
    if safe.as_os_str().is_empty() {
        return Err(AppError::BadRequest(format!("empty file path {raw:?}")));
    }
    Ok(safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_names() {
        validate_name("project", "acme-ui_2.0").unwrap();
    }

    #[test]
    fn rejects_bad_names() {
        for name in ["", ".hidden", "a/b", "a b", "..", "zażółć"] {
            assert!(validate_name("project", name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn slug_replaces_unsafe_characters() {
        assert_eq!(slugify("abc123 vs def456!"), "abc123-vs-def456");
        assert_eq!(slugify("../.."), "");
        assert_eq!(
            slugify("branch fix-x -> develop (21-06-2026)"),
            "branch-fix-x-develop-21-06-2026"
        );
    }

    #[test]
    fn tags_are_normalized() {
        assert_eq!(normalize_tags(["APP", " egui ", "app", ""]).unwrap(), ["app", "egui"]);
        normalize_tags(["two words"]).unwrap_err();
    }

    #[test]
    fn relative_path_rejects_traversal() {
        safe_relative_path("../x").unwrap_err();
        safe_relative_path("/etc/passwd").unwrap_err();
        safe_relative_path("a/../../x").unwrap_err();
        safe_relative_path("").unwrap_err();
    }

    #[test]
    fn relative_path_keeps_subdirectories() {
        assert_eq!(
            safe_relative_path("./shots/a.png").unwrap(),
            PathBuf::from("shots/a.png")
        );
    }
}
