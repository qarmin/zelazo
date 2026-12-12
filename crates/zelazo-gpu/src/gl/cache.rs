//! Linked programs kept on disk between runs (`glGetProgramBinary`): a weak GPU's driver takes hundreds of
//! milliseconds to compile the shaders of a renderer, and a program loaded from its binary takes a few. A file is
//! named by a hash of the driver, the level, both sources and the attributes, so another driver or another shader
//! never reads it; a binary the driver refuses (it was updated without a new version string) is compiled again and
//! written anew.
//!
//! File format, version 1: `ZGLP`, the version, the binary format, the length of the binary (all little endian
//! u32), then the binary.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use glow::HasContext;

use super::GlLevel;

const MAGIC: &[u8; 4] = b"ZGLP";
const VERSION: u32 = 1;
const HEADER: usize = 16;

static DIRECTORY: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Keeps the linked programs of every renderer made from now on in `directory`, or nowhere with `None` (the default).
/// Process-wide, as the driver whose programs it holds.
pub fn set_program_cache(directory: Option<PathBuf>) {
    *DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner) = directory;
}

pub fn program_cache() -> Option<PathBuf> {
    DIRECTORY.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The file of one program, when there is a cache and the context can hand out and take back binaries.
pub(super) fn file_of(gl: &glow::Context, level: GlLevel, sources: [&str; 2], attributes: &[&str]) -> Option<PathBuf> {
    let directory = program_cache()?;
    if !supported(gl, level) {
        return None;
    }
    // SAFETY: the context is current (the module's contract).
    let driver = unsafe { [glow::VERSION, glow::RENDERER, glow::VENDOR].map(|name| gl.get_parameter_string(name)) };
    let mut hasher = std::hash::DefaultHasher::new();
    (VERSION, driver, level.name(), sources, attributes).hash(&mut hasher);
    Some(directory.join(format!("{:016x}.bin", hasher.finish())))
}

fn supported(gl: &glow::Context, level: GlLevel) -> bool {
    let extension = match level {
        GlLevel::Gles3 => None,
        GlLevel::Gles2 => Some("GL_OES_get_program_binary"),
        GlLevel::Desktop => Some("GL_ARB_get_program_binary"),
    };
    // SAFETY: the context is current (the module's contract).
    let formats = unsafe { gl.get_parameter_i32(glow::NUM_PROGRAM_BINARY_FORMATS) };
    formats > 0 && extension.is_none_or(|name| gl.supported_extensions().contains(name))
}

/// The program in `file`, linked as it was; `None` when there is none or the driver refuses it.
pub(super) fn load(gl: &glow::Context, file: &Path) -> Option<glow::Program> {
    let bytes = std::fs::read(file).ok()?;
    let binary = parse(&bytes)?;
    // SAFETY: the context is current (the module's contract); the program is made here.
    unsafe {
        let program = gl.create_program().ok()?;
        gl.program_binary(program, &binary);
        if gl.get_program_link_status(program) {
            return Some(program);
        }
        gl.delete_program(program);
    }
    None
}

/// Writes the binary of a linked `program` to `file`, through a file of its own renamed into place so a reader never
/// sees half of it. Failing is only a slower next start.
pub(super) fn store(gl: &glow::Context, program: glow::Program, file: &Path) {
    // SAFETY: the context is current (the module's contract) and made the program.
    let Some(binary) = (unsafe { gl.get_program_binary(program) }) else {
        return;
    };
    if binary.buffer.is_empty() {
        return;
    }
    let mut bytes = Vec::with_capacity(HEADER + binary.buffer.len());
    bytes.extend_from_slice(MAGIC);
    for number in [
        VERSION,
        binary.format,
        u32::try_from(binary.buffer.len()).unwrap_or(u32::MAX),
    ] {
        bytes.extend_from_slice(&number.to_le_bytes());
    }
    bytes.extend_from_slice(&binary.buffer);
    let partial = file.with_extension(format!("{}.part", std::process::id()));
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&partial, &bytes));
    if written.and_then(|()| std::fs::rename(&partial, file)).is_err() {
        drop(std::fs::remove_file(&partial));
    }
}

fn parse(bytes: &[u8]) -> Option<glow::ProgramBinary> {
    let number = |at: usize| -> Option<u32> { Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)) };
    if bytes.get(..4)? != MAGIC || number(4)? != VERSION {
        return None;
    }
    let (format, length) = (number(8)?, number(12)? as usize);
    let buffer = bytes.get(HEADER..)?;
    (buffer.len() == length).then(|| glow::ProgramBinary {
        buffer: buffer.to_vec(),
        format,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_back_only_when_whole_and_of_this_version() {
        let mut bytes = MAGIC.to_vec();
        for number in [VERSION, 7, 3] {
            bytes.extend_from_slice(&number.to_le_bytes());
        }
        bytes.extend_from_slice(&[1, 2, 3]);
        let binary = parse(&bytes).unwrap();
        assert_eq!((binary.format, binary.buffer), (7, vec![1, 2, 3]));
        assert!(parse(&bytes[..bytes.len() - 1]).is_none(), "cut short");
        let mut newer = bytes.clone();
        newer[4] = 2;
        assert!(parse(&newer).is_none(), "another version");
        assert!(parse(b"ZGL").is_none());
    }
}
