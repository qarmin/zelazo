//! A COFF object with one `.rsrc` section, the form in which `cvtres` hands resources to the linker.
//! Layout: <https://learn.microsoft.com/windows/win32/debug/pe-format> (the .rsrc section).

use std::collections::BTreeMap;

const FILE_HEADER: usize = 20;
const SECTION_HEADER: usize = 40;
const DIRECTORY_HEADER: usize = 16;
const DIRECTORY_ENTRY: usize = 8;
const DATA_ENTRY: usize = 16;
const DATA_ALIGNMENT: usize = 8;
/// Set in an entry that leads to another directory instead of data.
const SUBDIRECTORY: u32 = 0x8000_0000;
/// Initialized data, readable, aligned to 8 bytes.
const SECTION_FLAGS: u32 = 0x4000_0040 | 0x0040_0000;
const SYMBOL_STATIC: u8 = 3;
const SYMBOL_ABSOLUTE: i16 = -1;
/// What `cvtres` says of its objects: made for `/SAFESEH`, without which a 32-bit link refuses them.
const SAFE_SEH: u32 = 0x11;
const LANGUAGE_EN_US: u32 = 0x409;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ResourceType {
    Icon = 3,
    IconGroup = 14,
    Version = 16,
    Manifest = 24,
}

pub(crate) struct Resource {
    pub kind: ResourceType,
    pub id: u16,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Machine {
    X86,
    X86_64,
    Aarch64,
}

impl Machine {
    /// By the name in `CARGO_CFG_TARGET_ARCH`.
    pub(crate) fn of(architecture: &str) -> Option<Self> {
        match architecture {
            "x86" => Some(Self::X86),
            "x86_64" => Some(Self::X86_64),
            "aarch64" => Some(Self::Aarch64),
            _ => None,
        }
    }

    const fn code(self) -> u16 {
        match self {
            Self::X86 => 0x14C,
            Self::X86_64 => 0x8664,
            Self::Aarch64 => 0xAA64,
        }
    }

    /// The relocation to a 32-bit address relative to the image.
    const fn image_relative(self) -> u16 {
        match self {
            Self::X86 => 7,
            Self::X86_64 => 3,
            Self::Aarch64 => 2,
        }
    }
}

struct Section {
    bytes: Vec<u8>,
    /// Where the addresses of the data are, which the linker makes relative to the image.
    relocations: Vec<u32>,
}

pub(crate) fn object(machine: Machine, resources: Vec<Resource>) -> Vec<u8> {
    let section = section(resources);
    let data_at = FILE_HEADER + SECTION_HEADER;
    let relocations_at = data_at + section.bytes.len();
    let symbols_at = relocations_at + section.relocations.len() * 10;

    let mut out = Vec::with_capacity(symbols_at + 64);
    put16(&mut out, machine.code());
    put16(&mut out, 1);
    put32(&mut out, 0);
    put32(&mut out, symbols_at as u32);
    put32(&mut out, 2);
    put32(&mut out, 0);

    out.extend(b".rsrc\0\0\0");
    put32(&mut out, 0);
    put32(&mut out, 0);
    put32(&mut out, section.bytes.len() as u32);
    put32(&mut out, data_at as u32);
    put32(&mut out, relocations_at as u32);
    put32(&mut out, 0);
    put16(&mut out, section.relocations.len() as u16);
    put16(&mut out, 0);
    put32(&mut out, SECTION_FLAGS);

    out.extend(&section.bytes);
    for at in &section.relocations {
        put32(&mut out, *at);
        put32(&mut out, 0);
        put16(&mut out, machine.image_relative());
    }
    symbol(&mut out, *b".rsrc\0\0\0", 0, 1);
    symbol(&mut out, *b"@feat.00", SAFE_SEH, SYMBOL_ABSOLUTE);
    // The string table: only its own length.
    put32(&mut out, 4);
    out
}

fn symbol(out: &mut Vec<u8>, name: [u8; 8], value: u32, section: i16) {
    out.extend(name);
    put32(out, value);
    out.extend(section.to_le_bytes());
    put16(out, 0);
    out.extend([SYMBOL_STATIC, 0]);
}

/// Directories of types, of ids and of languages, then the data entries, then the data.
fn section(resources: Vec<Resource>) -> Section {
    let mut types: BTreeMap<ResourceType, BTreeMap<u16, Vec<u8>>> = BTreeMap::new();
    let count = resources.len();
    for resource in resources {
        types
            .entry(resource.kind)
            .or_default()
            .insert(resource.id, resource.data);
    }
    let directory = |entries: usize| DIRECTORY_HEADER + entries * DIRECTORY_ENTRY;
    let languages_at = directory(types.len()) + types.values().map(|ids| directory(ids.len())).sum::<usize>();
    let entries_at = languages_at + count * directory(1);
    let data_at = (entries_at + count * DATA_ENTRY).next_multiple_of(DATA_ALIGNMENT);

    let mut bytes = Vec::new();
    directory_header(&mut bytes, types.len());
    let mut ids_at = directory(types.len());
    for (kind, ids) in &types {
        put32(&mut bytes, *kind as u32);
        put32(&mut bytes, ids_at as u32 | SUBDIRECTORY);
        ids_at += directory(ids.len());
    }
    let mut language_at = languages_at;
    for ids in types.values() {
        directory_header(&mut bytes, ids.len());
        for id in ids.keys() {
            put32(&mut bytes, u32::from(*id));
            put32(&mut bytes, language_at as u32 | SUBDIRECTORY);
            language_at += directory(1);
        }
    }
    for index in 0..count {
        directory_header(&mut bytes, 1);
        put32(&mut bytes, LANGUAGE_EN_US);
        put32(&mut bytes, (entries_at + index * DATA_ENTRY) as u32);
    }
    let mut relocations = Vec::new();
    let mut at = data_at;
    for data in types.values().flat_map(BTreeMap::values) {
        relocations.push(bytes.len() as u32);
        put32(&mut bytes, at as u32);
        put32(&mut bytes, data.len() as u32);
        put32(&mut bytes, 0);
        put32(&mut bytes, 0);
        at = (at + data.len()).next_multiple_of(DATA_ALIGNMENT);
    }
    for data in types.values().flat_map(BTreeMap::values) {
        bytes.resize(bytes.len().next_multiple_of(DATA_ALIGNMENT), 0);
        bytes.extend(data);
    }
    bytes.resize(bytes.len().next_multiple_of(DATA_ALIGNMENT), 0);
    Section { bytes, relocations }
}

fn directory_header(out: &mut Vec<u8>, ids: usize) {
    out.extend([0; DIRECTORY_HEADER - 2]);
    put16(out, ids as u16);
}

pub(crate) fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_le_bytes());
}

pub(crate) fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    }

    /// Goes down the three directories as Windows does.
    fn find(section: &Section, path: [u32; 3]) -> Option<&[u8]> {
        let mut at = 0;
        for id in path {
            let count = usize::from(u16::from_le_bytes(section.bytes[at + 14..at + 16].try_into().unwrap()));
            let entry = (0..count)
                .map(|index| at + DIRECTORY_HEADER + index * DIRECTORY_ENTRY)
                .find(|entry| u32_at(&section.bytes, *entry) == id)?;
            at = (u32_at(&section.bytes, entry + 4) & !SUBDIRECTORY) as usize;
        }
        assert!(section.relocations.contains(&(at as u32)));
        let start = u32_at(&section.bytes, at) as usize;
        Some(&section.bytes[start..start + u32_at(&section.bytes, at + 4) as usize])
    }

    fn resource(kind: ResourceType, id: u16, data: &[u8]) -> Resource {
        Resource {
            kind,
            id,
            data: data.to_vec(),
        }
    }

    #[test]
    fn every_resource_is_found_by_type_id_and_language() {
        let section = section(vec![
            resource(ResourceType::Version, 1, b"version"),
            resource(ResourceType::Icon, 2, b"second"),
            resource(ResourceType::Icon, 1, b"first icon"),
            resource(ResourceType::IconGroup, 1, b"group"),
        ]);
        assert_eq!(find(&section, [3, 1, LANGUAGE_EN_US]), Some(&b"first icon"[..]));
        assert_eq!(find(&section, [3, 2, LANGUAGE_EN_US]), Some(&b"second"[..]));
        assert_eq!(find(&section, [14, 1, LANGUAGE_EN_US]), Some(&b"group"[..]));
        assert_eq!(find(&section, [16, 1, LANGUAGE_EN_US]), Some(&b"version"[..]));
        assert_eq!(find(&section, [16, 2, LANGUAGE_EN_US]), None);
        assert_eq!(section.relocations.len(), 4);
    }

    #[test]
    fn the_headers_point_at_the_relocations_and_symbols() {
        let object = object(Machine::X86_64, vec![resource(ResourceType::Icon, 1, b"icon")]);
        assert_eq!(object[..2], 0x8664_u16.to_le_bytes());
        let symbols = u32_at(&object, 8) as usize;
        assert_eq!(&object[symbols..symbols + 5], b".rsrc");
        assert_eq!(symbols, u32_at(&object, FILE_HEADER + 24) as usize + 10);
        assert_eq!(object.len(), symbols + 2 * 18 + 4);
    }
}
