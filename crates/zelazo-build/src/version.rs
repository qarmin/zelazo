//! `VS_VERSIONINFO`: the "Details" tab of a file's properties and the name in the Task Manager.
//! Layout: <https://learn.microsoft.com/windows/win32/menurc/vs-versioninfo>.

use crate::coff::{Resource, ResourceType, put16, put32};

const SIGNATURE: u32 = 0xFEEF_04BD;
const STRUCTURE_VERSION: u32 = 0x0001_0000;
const ALL_FLAGS: u32 = 0x3F;
const PRERELEASE: u32 = 0x2;
const WINDOWS_NT: u32 = 0x0004_0004;
const APPLICATION: u32 = 1;
const LANGUAGE_EN_US: u16 = 0x409;
const UNICODE: u16 = 1200;
/// The two above, as the key of a string table.
const STRINGS_KEY: &str = "040904B0";
const VERSION_ID: u16 = 1;

#[derive(Clone, Copy)]
enum ValueType {
    Binary = 0,
    Text = 1,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct VersionInfo {
    pub version: String,
    pub description: String,
    pub company: String,
    pub product: String,
    pub copyright: String,
}

impl VersionInfo {
    pub(crate) fn resource(&self) -> Resource {
        let strings = [
            ("CompanyName", &self.company),
            ("FileDescription", &self.description),
            ("FileVersion", &self.version),
            ("LegalCopyright", &self.copyright),
            ("ProductName", &self.product),
            ("ProductVersion", &self.version),
        ];
        let strings: Vec<Vec<u8>> = strings
            .into_iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(key, text)| {
                let value = wide(text);
                block(key, ValueType::Text, value.len() / 2, &value, &[])
            })
            .collect();
        let table = block(STRINGS_KEY, ValueType::Text, 0, &[], &strings);
        let mut translation = Vec::new();
        put16(&mut translation, LANGUAGE_EN_US);
        put16(&mut translation, UNICODE);
        let translation = block("Translation", ValueType::Binary, translation.len(), &translation, &[]);
        let fixed = self.fixed();
        let children = [
            block("StringFileInfo", ValueType::Text, 0, &[], &[table]),
            block("VarFileInfo", ValueType::Text, 0, &[], &[translation]),
        ];
        Resource {
            kind: ResourceType::Version,
            id: VERSION_ID,
            data: block("VS_VERSION_INFO", ValueType::Binary, fixed.len(), &fixed, &children),
        }
    }

    fn fixed(&self) -> Vec<u8> {
        let [major, minor, patch] = numbers(&self.version);
        let flags = if self.version.contains('-') { PRERELEASE } else { 0 };
        let (high, low) = (major << 16 | minor, patch << 16);
        let mut out = Vec::new();
        for value in [
            SIGNATURE,
            STRUCTURE_VERSION,
            high,
            low,
            high,
            low,
            ALL_FLAGS,
            flags,
            WINDOWS_NT,
            APPLICATION,
            0,
            0,
            0,
        ] {
            put32(&mut out, value);
        }
        out
    }
}

/// `1.2.3-beta.1` as 1, 2 and 3; a part over 65535 does not fit and is the largest that does.
fn numbers(version: &str) -> [u32; 3] {
    let release = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts = release
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0).min(u32::from(u16::MAX)));
    std::array::from_fn(|_| parts.next().unwrap_or(0))
}

/// The shape every part of the structure has. `value_length` counts characters in a text and bytes elsewhere.
fn block(key: &str, kind: ValueType, value_length: usize, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    put16(&mut out, 0);
    put16(&mut out, value_length as u16);
    put16(&mut out, kind as u16);
    out.extend(wide(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        if !part.is_empty() {
            out.resize(out.len().next_multiple_of(4), 0);
            out.extend(part);
        }
    }
    let length = (out.len() as u16).to_le_bytes();
    out.splice(..2, length);
    out
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_three_numbers() {
        assert_eq!(numbers("1.2.3"), [1, 2, 3]);
        assert_eq!(numbers("1.2.3-beta.4+build"), [1, 2, 3]);
        assert_eq!(numbers("70000.1"), [65535, 1, 0]);
        assert_eq!(numbers(""), [0, 0, 0]);
    }

    #[test]
    fn a_block_says_its_length_and_aligns_what_it_holds() {
        let bytes = block("ab", ValueType::Text, 2, &wide("x"), &[]);
        assert_eq!(bytes[..6], [16, 0, 2, 0, 1, 0]);
        assert_eq!(bytes[12..], [b'x', 0, 0, 0]);
    }

    #[test]
    fn empty_texts_are_left_out() {
        let info = VersionInfo {
            version: "1.0.0".to_owned(),
            ..VersionInfo::default()
        };
        let data = info.resource().data;
        let has = |text: &str| {
            data.windows(text.len() * 2)
                .any(|part| part == &wide(text)[..text.len() * 2])
        };
        assert!(has("FileVersion"));
        assert!(!has("CompanyName"));
        assert_eq!(usize::from(u16::from_le_bytes([data[0], data[1]])), data.len());
    }
}
