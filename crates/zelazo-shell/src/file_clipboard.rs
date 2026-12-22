//! Files on the desktop's clipboard with the copy or cut mark file managers read (`x-special/gnome-copied-files`,
//! `application/x-kde-cutselection`), which arboard cannot offer: on Wayland through the data control protocol, else
//! through X11 (also `XWayland` under GNOME, whose compositor has no data control).

use zelazo_app::{ClipboardData, ClipboardFiles};

mod wayland;
mod x11;
mod x11_drag;

pub(crate) use x11_drag::start as start_x11_drag;

const WAYLAND_DISPLAY: &str = "WAYLAND_DISPLAY";
const X11_DISPLAY: &str = "DISPLAY";
const TEXT_MIME: &str = "text/plain;charset=utf-8";

pub(crate) type Error = Box<dyn std::error::Error + Send + Sync>;

/// The way to the desktop's clipboard, found on first use.
#[derive(Default)]
pub(crate) enum FileClipboard {
    #[default]
    Untried,
    Wayland,
    X11,
    Absent,
}

impl FileClipboard {
    fn connected(&mut self) -> &Self {
        if matches!(self, Self::Untried) {
            *self = if std::env::var_os(WAYLAND_DISPLAY).is_some() && wayland::available() {
                Self::Wayland
            } else if std::env::var_os(X11_DISPLAY).is_some() && x11::available() {
                Self::X11
            } else {
                Self::Absent
            };
        }
        self
    }

    /// False when there is no desktop clipboard to hold files.
    pub(crate) fn set(&mut self, files: &ClipboardFiles) -> bool {
        let done = match self.connected() {
            Self::Wayland => wayland::set(files),
            Self::X11 => x11::set(files),
            Self::Untried | Self::Absent => return false,
        };
        done.inspect_err(|error| log::warn!("clipboard files: {error}")).is_ok()
    }

    /// `None` when there is no desktop clipboard.
    pub(crate) fn get(&mut self) -> Option<ClipboardFiles> {
        let got = match self.connected() {
            Self::Wayland => wayland::get(),
            Self::X11 => x11::get(),
            Self::Untried | Self::Absent => return None,
        };
        Some(got.unwrap_or_else(|error| {
            log::debug!("clipboard files: {error}");
            ClipboardFiles::default()
        }))
    }
}

impl FileClipboard {
    /// `None` when there is no desktop clipboard or it offers none of the `wanted` types.
    pub(crate) fn data(&mut self, wanted: &[String]) -> Option<ClipboardData> {
        let got = match self.connected() {
            Self::Wayland => wayland::data(wanted),
            Self::X11 => x11::data(wanted),
            Self::Untried | Self::Absent => return None,
        };
        got.inspect_err(|error| log::debug!("clipboard data: {error}"))
            .ok()
            .flatten()
    }
}

/// The first of the `wanted` types the owner offers, fetched.
pub(crate) fn read_data(
    offered: &[String],
    wanted: &[String],
    fetch: impl FnOnce(&str) -> Result<Vec<u8>, Error>,
) -> Result<Option<ClipboardData>, Error> {
    let Some(mime) = wanted.iter().find(|mime| offered.contains(mime)) else {
        return Ok(None);
    };
    Ok(Some(ClipboardData {
        mime: mime.clone(),
        bytes: fetch(mime)?,
    }))
}

/// What is offered for `files`: (MIME type, content), the richest first.
pub(crate) fn offers(files: &ClipboardFiles) -> Vec<(&'static str, Vec<u8>)> {
    let mut offers = vec![
        (zelazo_app::GNOME_FILES_MIME, files.gnome().into_bytes()),
        (zelazo_app::URI_LIST_MIME, files.uri_list().into_bytes()),
        (TEXT_MIME, files.text().into_bytes()),
    ];
    if let Some(mark) = files.kde_cut() {
        offers.push((zelazo_app::KDE_CUT_MIME, mark.as_bytes().to_vec()));
    }
    offers
}

/// Reads the files from what the owner offers, given a way to fetch one MIME type.
pub(crate) fn read(
    offered: &[String],
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>, Error>,
) -> Result<ClipboardFiles, Error> {
    let has = |mime: &str| offered.iter().any(|offer| offer == mime);
    if has(zelazo_app::GNOME_FILES_MIME)
        && let Some(files) = ClipboardFiles::from_gnome(&fetch(zelazo_app::GNOME_FILES_MIME)?)
    {
        return Ok(files);
    }
    if !has(zelazo_app::URI_LIST_MIME) {
        return Ok(ClipboardFiles::default());
    }
    let list = fetch(zelazo_app::URI_LIST_MIME)?;
    let cut = if has(zelazo_app::KDE_CUT_MIME) {
        fetch(zelazo_app::KDE_CUT_MIME).ok()
    } else {
        None
    };
    Ok(ClipboardFiles::from_uri_list(&list, cut.as_deref()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use zelazo_app::ClipboardAction;

    use super::*;

    #[test]
    fn a_cut_offered_by_us_reads_back_as_a_cut_and_a_plain_uri_list_as_a_copy() {
        let cut = ClipboardFiles::new(vec![PathBuf::from("/a b")], ClipboardAction::Cut);
        let offers = offers(&cut);
        let offered: Vec<String> = offers.iter().map(|(mime, _)| (*mime).to_owned()).collect();
        let fetch = |mime: &str| {
            let found = offers.iter().find(|(offer, _)| *offer == mime);
            Ok(found.map_or_else(Vec::new, |(_, bytes)| bytes.clone()))
        };
        assert_eq!(read(&offered, fetch).unwrap(), cut);
        let only_list = [
            zelazo_app::URI_LIST_MIME.to_owned(),
            zelazo_app::KDE_CUT_MIME.to_owned(),
        ];
        assert_eq!(read(&only_list, fetch).unwrap(), cut, "Dolphin's way");
        let copied = read(&only_list[..1], fetch).unwrap();
        assert_eq!(copied.action, ClipboardAction::Copy);
        assert!(read(&[TEXT_MIME.to_owned()], fetch).unwrap().is_empty());
    }

    #[test]
    fn data_comes_in_the_first_wanted_type_that_is_offered() {
        let offered = ["text/html".to_owned(), "image/jpeg".to_owned(), "image/png".to_owned()];
        let wanted = ["image/png".to_owned(), "image/jpeg".to_owned()];
        let fetch = |mime: &str| Ok(mime.as_bytes().to_vec());
        let got = read_data(&offered, &wanted, fetch).unwrap().unwrap();
        assert_eq!(
            (got.mime.as_str(), got.bytes.as_slice()),
            ("image/png", b"image/png".as_slice())
        );
        assert_eq!(read_data(&offered[..1], &wanted, fetch).unwrap(), None);
    }
}
