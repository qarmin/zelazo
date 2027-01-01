//! Files on the desktop's clipboard with the copy or cut mark file managers read (`x-special/gnome-copied-files`,
//! `application/x-kde-cutselection`) and content in formats of the application's, which arboard cannot offer: on Wayland through the data control protocol, else
//! through X11 (also `XWayland` under GNOME, whose compositor has no data control).

use zelazo_app::{ClipboardData, ClipboardFiles, ClipboardRoute};

mod wayland;
mod x11;
mod x11_drag;

pub(crate) use x11_drag::start as start_x11_drag;

const WAYLAND_DISPLAY: &str = "WAYLAND_DISPLAY";
const X11_DISPLAY: &str = "DISPLAY";
/// The types of plain text in UTF-8, by their names on X11 and Wayland.
const TEXTS: [&str; 3] = ["UTF8_STRING", zelazo_app::TEXT_MIME, "text/plain"];

pub(crate) type Error = Box<dyn std::error::Error + Send + Sync>;

/// A text from this size on goes out through the X11 thread of this module: arboard puts a whole text into one request,
/// so other clients get nothing past the 16 MiB a server takes, and its thread panics at 512 MiB. Smaller ones stay with
/// arboard, which hands them to a clipboard manager when the application ends.
const LARGE_TEXT: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    Clipboard,
    Primary,
}

/// The large texts this process put on the selections of X11.
#[derive(Default)]
pub(crate) struct LargeTexts {
    clipboard: Option<x11::OwnText>,
    primary: Option<x11::OwnText>,
}

impl LargeTexts {
    fn slot(&mut self, selection: Selection) -> &mut Option<x11::OwnText> {
        match selection {
            Selection::Clipboard => &mut self.clipboard,
            Selection::Primary => &mut self.primary,
        }
    }

    /// What this process copied, read without a way through the server.
    pub(crate) fn get(&mut self, selection: Selection) -> Option<String> {
        self.slot(selection).as_ref().and_then(x11::OwnText::get)
    }

    /// Something else goes to the selection now.
    pub(crate) fn forget(&mut self, selection: Selection) {
        *self.slot(selection) = None;
    }

    /// False when the text is not large or the desktop's clipboard is not that of X11. A large text X11 refuses is not
    /// left to arboard either, whose thread it would end.
    pub(crate) fn set(&mut self, selection: Selection, text: &str, clipboard: &mut FileClipboard) -> bool {
        self.forget(selection);
        if text.len() < LARGE_TEXT || !matches!(clipboard.connected(), FileClipboard::X11) {
            return false;
        }
        *self.slot(selection) = x11::set_text(selection, text)
            .inspect_err(|error| crate::startup::warn(&format!("clipboard: {error}")))
            .ok();
        true
    }
}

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
    /// The same way for another thread.
    pub(crate) fn another(&mut self) -> Self {
        match self.connected() {
            Self::Wayland => Self::Wayland,
            Self::X11 => Self::X11,
            Self::Untried | Self::Absent => Self::Absent,
        }
    }

    pub(crate) fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    pub(crate) fn is_wayland(&self) -> bool {
        matches!(self, Self::Wayland)
    }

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

    pub(crate) fn route(&mut self) -> ClipboardRoute {
        match self.connected() {
            Self::Wayland => ClipboardRoute::WaylandDataControl,
            Self::X11 if std::env::var_os(WAYLAND_DISPLAY).is_some() => ClipboardRoute::Xwayland,
            Self::X11 => ClipboardRoute::X11,
            Self::Untried | Self::Absent => ClipboardRoute::Process,
        }
    }

    /// False when there is no desktop clipboard to hold files.
    pub(crate) fn set(&mut self, files: &ClipboardFiles) -> bool {
        self.set_data(&offers(files))
    }

    /// False when there is no desktop clipboard to hold the formats.
    pub(crate) fn set_data(&mut self, formats: &[ClipboardData]) -> bool {
        let done = match self.connected() {
            Self::Wayland => wayland::set(formats),
            Self::X11 => x11::set(formats),
            Self::Untried | Self::Absent => return false,
        };
        done.inspect_err(|error| crate::startup::warn(&format!("clipboard: {error}")))
            .is_ok()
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
        self.data_of(Selection::Clipboard, wanted)
    }

    /// The text of a Wayland selection, `None` on any other way: arboard waits for good for an owner that stopped in the
    /// middle of it, and the window with it.
    pub(crate) fn wayland_text(&mut self, selection: Selection) -> Option<Result<String, Error>> {
        matches!(self.connected(), Self::Wayland).then(|| wayland::text(selection).map(as_text))
    }

    pub(crate) fn text(&mut self, selection: Selection) -> Option<String> {
        let data = self.data_of(selection, &TEXTS.map(str::to_owned))?;
        Some(as_text(data.bytes))
    }

    fn data_of(&mut self, selection: Selection, wanted: &[String]) -> Option<ClipboardData> {
        let got = match self.connected() {
            Self::Wayland => wayland::data(selection, wanted),
            Self::X11 => x11::data(selection, wanted),
            Self::Untried | Self::Absent => return None,
        };
        got.inspect_err(|error| log::debug!("clipboard data: {error}"))
            .ok()
            .flatten()
    }
}

fn as_text(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => String::from_utf8_lossy(error.as_bytes()).into_owned(),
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

/// What is offered for `files`, the richest first.
pub(crate) fn offers(files: &ClipboardFiles) -> Vec<ClipboardData> {
    let mut offers = vec![
        ClipboardData::new(zelazo_app::GNOME_FILES_MIME, files.gnome()),
        ClipboardData::new(zelazo_app::URI_LIST_MIME, files.uri_list()),
        ClipboardData::text(files.text()),
    ];
    if let Some(mark) = files.kde_cut() {
        offers.push(ClipboardData::new(zelazo_app::KDE_CUT_MIME, mark));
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
pub(crate) fn serve_slowly(selection: Selection, bytes: std::sync::Arc<[u8]>) {
    x11::serve_slowly(selection, bytes, std::time::Duration::from_millis(60));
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
        let offered: Vec<String> = offers.iter().map(|offer| offer.mime.clone()).collect();
        let fetch = |mime: &str| {
            let found = offers.iter().find(|offer| offer.mime == mime);
            Ok(found.map_or_else(Vec::new, |offer| offer.bytes.clone()))
        };
        assert_eq!(read(&offered, fetch).unwrap(), cut);
        let only_list = [
            zelazo_app::URI_LIST_MIME.to_owned(),
            zelazo_app::KDE_CUT_MIME.to_owned(),
        ];
        assert_eq!(read(&only_list, fetch).unwrap(), cut, "Dolphin's way");
        let copied = read(&only_list[..1], fetch).unwrap();
        assert_eq!(copied.action, ClipboardAction::Copy);
        assert!(read(&[zelazo_app::TEXT_MIME.to_owned()], fetch).unwrap().is_empty());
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
