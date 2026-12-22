//! The files through the Wayland data control protocol (wl-clipboard-rs, the library arboard uses there).

use std::io::Read;

use wl_clipboard_rs::{copy, paste};
use zelazo_app::ClipboardFiles;

use super::{Error, offers, read};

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

pub(super) fn set(files: &ClipboardFiles) -> Result<(), Error> {
    let sources = offers(files)
        .into_iter()
        .map(|(mime, bytes)| copy::MimeSource {
            source: copy::Source::Bytes(bytes.into_boxed_slice()),
            mime_type: copy::MimeType::Specific(mime.to_owned()),
        })
        .collect();
    let mut options = copy::Options::new();
    options.clipboard(copy::ClipboardType::Regular);
    options.copy_multi(sources)?;
    Ok(())
}

pub(super) fn get() -> Result<ClipboardFiles, Error> {
    let offered = match paste::get_mime_types_ordered(paste::ClipboardType::Regular, paste::Seat::Unspecified) {
        Ok(offered) => offered,
        Err(paste::Error::ClipboardEmpty | paste::Error::NoSeats) => return Ok(ClipboardFiles::default()),
        Err(error) => return Err(error.into()),
    };
    read(&offered, |mime| {
        let (mut pipe, _) = paste::get_contents(
            paste::ClipboardType::Regular,
            paste::Seat::Unspecified,
            paste::MimeType::Specific(mime),
        )?;
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}
