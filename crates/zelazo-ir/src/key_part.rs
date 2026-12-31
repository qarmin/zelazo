//! Names from the data of an application as parts of keys.

use std::{borrow::Cow, fmt::Write as _};

use crate::NodeKey;

/// Room is left for the names of the widget and its parts around it (`MAX_KEY_LEN` of the validation).
const LONGEST: usize = 64;
/// How much of a longer name stays readable, before its digest.
const READABLE: usize = 40;

/// A name nobody chose to be an id (a file, a channel, a person) as a part of a key: as it is when a key may hold it,
/// else with `_` for every other character, cut when it is long, and with a digest of the whole, so that two names
/// stay two keys. The same name gives the same part in every run.
///
/// ```
/// # use zelazo_ir::{NodeKey, key_part};
/// let key = NodeKey::joined("channel-", &key_part("#linux"));
/// assert!(key.is_valid() && key.as_str().starts_with("channel-_linux."));
/// assert_eq!(key_part("main.rs"), "main.rs");
/// ```
pub fn key_part(name: &str) -> Cow<'_, str> {
    if name.len() <= LONGEST && NodeKey::new(name).is_valid() {
        return Cow::Borrowed(name);
    }
    let allowed = |letter: char| {
        if letter.is_ascii_alphanumeric() || "_.:-".contains(letter) {
            letter
        } else {
            '_'
        }
    };
    let mut part: String = name.chars().map(allowed).take(READABLE).collect();
    let _ = write!(part, ".{:016x}", digest(name.as_bytes()));
    Cow::Owned(part)
}

/// FNV-1a: a tree written today is compared with one of another version, so the digest may not change with the compiler.
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_name_gives_a_valid_part_and_two_names_two_of_them() {
        let long = "a".repeat(300);
        let names = [
            "#linux",
            "##linux",
            "_linux",
            "",
            "żółć",
            "src/main.rs",
            "src_main.rs",
            &long,
        ];
        let parts: std::collections::BTreeSet<String> = names.iter().map(|name| key_part(name).into_owned()).collect();
        assert_eq!(parts.len(), names.len(), "{parts:?}");
        for part in &parts {
            assert!(NodeKey::new(part).is_valid() && part.len() <= LONGEST, "{part}");
        }
        assert_eq!(key_part("#linux"), "_linux.1edf56ef1ca05478");
    }
}
