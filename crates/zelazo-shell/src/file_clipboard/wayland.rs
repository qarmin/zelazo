//! The files through the Wayland data control protocol (wl-clipboard-rs, the library arboard uses there).

use std::{
    io::{self, Read},
    os::fd::AsFd,
    time::Duration,
};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use wl_clipboard_rs::{copy, paste};
use zelazo_app::{ClipboardData, ClipboardFiles};

use super::{Error, Selection, read, read_data};

/// An owner that sends nothing for so long has stopped: the window waits for the text and must not wait for good.
const SILENCE: Duration = Duration::from_secs(5);
const PIECE: usize = 64 * 1024;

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

/// The bytes of the clipboard as text, in the best of the types for it; an empty clipboard or one without text is an
/// error.
pub(super) fn text(selection: Selection) -> Result<Vec<u8>, Error> {
    let (pipe, _) = paste::get_contents(kind(selection), paste::Seat::Unspecified, paste::MimeType::Text)?;
    Ok(read_while_it_comes(pipe, SILENCE)?)
}

fn fetch(kind: paste::ClipboardType, mime: &str) -> Result<Vec<u8>, Error> {
    let (pipe, _) = paste::get_contents(kind, paste::Seat::Unspecified, paste::MimeType::Specific(mime))?;
    Ok(read_while_it_comes(pipe, SILENCE)?)
}

/// Reads to the end, however long that takes, as long as something comes every `silence`.
fn read_while_it_comes(mut pipe: impl Read + AsFd, silence: Duration) -> io::Result<Vec<u8>> {
    let timeout = Timespec::try_from(silence).map_err(io::Error::other)?;
    let (mut bytes, mut piece) = (Vec::new(), vec![0; PIECE]);
    loop {
        match poll(&mut [PollFd::new(&pipe, PollFlags::IN)], Some(&timeout)) {
            Ok(0) => {
                let sent = bytes.len();
                let message = format!("the application that owns the clipboard stopped after {sent} bytes");
                return Err(io::Error::new(io::ErrorKind::TimedOut, message));
            }
            Err(rustix::io::Errno::INTR) => continue,
            ready => ready?,
        };
        match pipe.read(&mut piece) {
            Ok(0) => return Ok(bytes),
            Ok(read) => bytes.extend(piece.iter().take(read)),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Write, thread, time::Instant};

    use super::*;

    #[test]
    fn a_slow_owner_is_waited_for_and_one_that_stopped_is_not() {
        let (reader, mut writer) = io::pipe().unwrap();
        let sent = thread::spawn(move || {
            for _ in 0..4 {
                writer.write_all(&vec![7; 100_000]).unwrap();
                thread::sleep(Duration::from_millis(60));
            }
        });
        let got = read_while_it_comes(reader, Duration::from_secs(2)).unwrap();
        assert_eq!(got.len(), 400_000);
        sent.join().unwrap();

        let (reader, mut writer) = io::pipe().unwrap();
        writer.write_all(b"half").unwrap();
        let began = Instant::now();
        let error = read_while_it_comes(reader, Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert!(began.elapsed() < Duration::from_secs(2));
        drop(writer);
    }
}
