//! The files through the Wayland data control protocol (wl-clipboard-rs, the library arboard uses there).

use std::io::Read;

use wl_clipboard_rs::{copy, paste};
use zelazo_app::{ClipboardData, ClipboardFiles};

use super::{Error, Selection, read, read_data};

fn kind(selection: Selection) -> paste::ClipboardType {
    match selection {
        Selection::Clipboard => paste::ClipboardType::Regular,
        Selection::Primary => paste::ClipboardType::Primary,
    }
}

/// Whether the compositor has the data control protocol; an empty clipboard still counts.
pub(super) fn available() -> bool {
    match paste::get_mime_types(paste::ClipboardType::Regular, paste::Seat::Unspecified) {
        Ok(_) | Err(paste::Error::ClipboardEmpty | paste::Error::NoSeats) => true,
        Err(error) => {
            log::debug!("no Wayland data control: {error}");
            false
        }
    }
}

pub(super) fn set(formats: &[ClipboardData]) -> Result<(), Error> {
    let sources = formats
        .iter()
        .map(|format| copy::MimeSource {
            source: copy::Source::Bytes(format.bytes.clone().into_boxed_slice()),
            mime_type: copy::MimeType::Specific(format.mime.clone()),
        })
        .collect();
    let mut options = copy::Options::new();
    options.clipboard(copy::ClipboardType::Regular);
    options.copy_multi(sources)?;
    Ok(())
}

pub(super) fn get() -> Result<ClipboardFiles, Error> {
    let kind = paste::ClipboardType::Regular;
    let Some(offered) = offered(kind)? else {
        return Ok(ClipboardFiles::default());
    };
    read(&offered, |mime| fetch(kind, mime))
}

pub(super) fn data(selection: Selection, wanted: &[String]) -> Result<Option<ClipboardData>, Error> {
    let kind = kind(selection);
    let Some(offered) = offered(kind)? else {
        return Ok(None);
    };
    read_data(&offered, wanted, |mime| fetch(kind, mime))
}

/// The types the owner offers, `None` for an empty clipboard.
fn offered(kind: paste::ClipboardType) -> Result<Option<Vec<String>>, Error> {
    match paste::get_mime_types_ordered(kind, paste::Seat::Unspecified) {
        Ok(offered) => Ok(Some(offered)),
        Err(paste::Error::ClipboardEmpty | paste::Error::NoSeats) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn fetch(kind: paste::ClipboardType, mime: &str) -> Result<Vec<u8>, Error> {
    let (mut pipe, _) = paste::get_contents(kind, paste::Seat::Unspecified, paste::MimeType::Specific(mime))?;
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes)?;
    Ok(bytes)
}
