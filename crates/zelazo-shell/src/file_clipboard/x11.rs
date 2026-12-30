//! The clipboard through X11 selections, with x11rb (the library arboard and winit use there). Setting them starts a
//! thread with its own connection and a hidden window that owns `CLIPBOARD` and answers requests until another
//! client takes it over, large content in pieces (`INCR`); reading asks the owner for its targets and then for the richest file format.

use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
            Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};
use zelazo_app::{ClipboardData, ClipboardFiles};

use super::{Error, Selection, read, read_data};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        INCR,
        UTF8_STRING,
        ZELAZO_SELECTION,
    }
}

/// How long a reading waits for the owner of the clipboard.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_STEP: Duration = Duration::from_millis(2);
/// How much of a large content goes at once.
const PIECE: usize = 256 * 1024;
/// How long pieces are still handed out after another client took the clipboard over.
const LAST_PIECES_TIMEOUT: Duration = Duration::from_secs(5);
/// Room left in a request for the header of a property change.
pub(super) const REQUEST_HEADER: usize = 64;

pub(super) fn available() -> bool {
    RustConnection::connect(None)
        .inspect_err(|error| log::debug!("no X11 display: {error}"))
        .is_ok()
}

pub(super) struct Hidden {
    pub(super) connection: RustConnection,
    pub(super) window: Window,
    atoms: Atoms,
}

impl Hidden {
    pub(super) fn open() -> Result<Self, Error> {
        let (connection, screen) = RustConnection::connect(None)?;
        let root = connection.setup().roots.get(screen).ok_or("no X11 screen")?.root;
        let window = connection.generate_id()?;
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        connection.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            x11rb::COPY_FROM_PARENT,
            &aux,
        )?;
        let atoms = Atoms::new(&connection)?.reply()?;
        Ok(Self {
            connection,
            window,
            atoms,
        })
    }

    pub(super) fn atom(&self, name: &str) -> Result<Atom, Error> {
        Ok(self.connection.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    fn selection(&self, selection: Selection) -> Atom {
        match selection {
            Selection::Clipboard => self.atoms.CLIPBOARD,
            Selection::Primary => AtomEnum::PRIMARY.into(),
        }
    }

    fn name(&self, atom: Atom) -> Option<String> {
        let reply = self.connection.get_atom_name(atom).ok()?.reply().ok()?;
        String::from_utf8(reply.name).ok()
    }

    /// The next event, or `None` once `deadline` passed.
    pub(super) fn event_until(&self, deadline: Instant) -> Result<Option<Event>, Error> {
        loop {
            if let Some(event) = self.connection.poll_for_event()? {
                return Ok(Some(event));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(POLL_STEP);
        }
    }
}

/// What a selection holds: each target with its bytes.
pub(super) type Served = Vec<(Atom, Arc<[u8]>)>;

/// A text a thread of this process hands out; the thread is what keeps it in memory.
pub(super) struct OwnText {
    text: Weak<[u8]>,
    selection: Selection,
    window: Window,
}

impl OwnText {
    /// `None` once another client took the selection over; the server is asked, since the thread learns of it later.
    pub(super) fn get(&self) -> Option<String> {
        let text = self.text.upgrade()?;
        let hidden = Hidden::open().ok()?;
        let selection = hidden.selection(self.selection);
        let owner = hidden.connection.get_selection_owner(selection).ok()?.reply().ok()?;
        (owner.owner == self.window).then(|| String::from_utf8(text.to_vec()).ok())?
    }
}

pub(super) fn set(formats: &[ClipboardData]) -> Result<(), Error> {
    let hidden = Hidden::open()?;
    let mut served = Served::new();
    for format in formats {
        let bytes: Arc<[u8]> = format.bytes.as_slice().into();
        if format.as_text().is_some() {
            served.push((hidden.atoms.UTF8_STRING, Arc::clone(&bytes)));
        }
        served.push((hidden.atom(&format.mime)?, bytes));
    }
    own(hidden, Selection::Clipboard, served)
}

pub(super) fn set_text(selection: Selection, text: &str) -> Result<OwnText, Error> {
    let hidden = Hidden::open()?;
    let bytes: Arc<[u8]> = text.as_bytes().into();
    let own_text = OwnText {
        text: Arc::downgrade(&bytes),
        selection,
        window: hidden.window,
    };
    let served = vec![
        (hidden.atoms.UTF8_STRING, Arc::clone(&bytes)),
        (hidden.atom(zelazo_app::TEXT_MIME)?, bytes),
    ];
    own(hidden, selection, served)?;
    Ok(own_text)
}

/// Takes the selection over and starts the thread that hands `served` out.
fn own(hidden: Hidden, selection: Selection, served: Served) -> Result<(), Error> {
    let selection = hidden.selection(selection);
    hidden
        .connection
        .set_selection_owner(hidden.window, selection, CURRENT_TIME)?;
    if hidden.connection.get_selection_owner(selection)?.reply()?.owner != hidden.window {
        return Err("another client kept the X11 selection".into());
    }
    std::thread::Builder::new()
        .name("zelazo-clipboard".to_owned())
        .spawn(move || {
            if let Err(error) = serve(&hidden, &served) {
                log::warn!("clipboard: {error}");
            }
        })?;
    Ok(())
}

/// Content on its way to a window in pieces: it deletes the property to ask for the next one.
pub(super) struct Sending {
    to: Window,
    property: Atom,
    target: Atom,
    bytes: Arc<[u8]>,
    sent: usize,
}

/// Answers requests for the content until another client owns the clipboard.
fn serve(hidden: &Hidden, served: &[(Atom, Arc<[u8]>)]) -> Result<(), Error> {
    let limit = hidden.connection.maximum_request_bytes().saturating_sub(REQUEST_HEADER);
    let mut sending = Vec::new();
    let mut ends_at = None;
    loop {
        let event = match ends_at {
            None => hidden.connection.wait_for_event()?,
            Some(_) if sending.is_empty() => return Ok(()),
            Some(deadline) => match hidden.event_until(deadline)? {
                Some(event) => event,
                None => return Ok(()),
            },
        };
        match event {
            Event::SelectionClear(_) => ends_at = Some(Instant::now() + LAST_PIECES_TIMEOUT),
            Event::SelectionRequest(request) => answer(hidden, served, limit, &request, Some(&mut sending))?,
            Event::PropertyNotify(notify) if notify.state == Property::DELETE => {
                send_piece(hidden, &mut sending, notify.window, notify.atom)?;
            }
            _ => {}
        }
    }
}

/// The next piece for the window that took the last one; an empty one ends.
fn send_piece(hidden: &Hidden, sending: &mut Vec<Sending>, to: Window, property: Atom) -> Result<(), Error> {
    let Some(at) = sending.iter().position(|s| s.to == to && s.property == property) else {
        return Ok(());
    };
    let Some(current) = sending.get_mut(at) else {
        return Ok(());
    };
    let end = (current.sent + PIECE).min(current.bytes.len());
    let piece = current.bytes.get(current.sent..end).unwrap_or_default();
    let last = piece.is_empty();
    hidden
        .connection
        .change_property8(PropMode::REPLACE, to, property, current.target, piece)?;
    current.sent = end;
    if last {
        sending.remove(at);
        if sending.iter().all(|s| s.to != to) {
            watch_properties(hidden, to, EventMask::NO_EVENT)?;
        }
    }
    hidden.connection.flush()?;
    Ok(())
}

fn watch_properties(hidden: &Hidden, of: Window, mask: EventMask) -> Result<(), Error> {
    let events = ChangeWindowAttributesAux::new().event_mask(mask);
    hidden.connection.change_window_attributes(of, &events)?;
    Ok(())
}

/// Content that does not fit into one request goes in pieces when there is a `sending` to remember it in.
pub(super) fn answer(
    hidden: &Hidden,
    served: &[(Atom, Arc<[u8]>)],
    limit: usize,
    request: &SelectionRequestEvent,
    sending: Option<&mut Vec<Sending>>,
) -> Result<(), Error> {
    // A client from before ICCCM 2 leaves the property out: the target is the property then.
    let property = if request.property == NONE {
        request.target
    } else {
        request.property
    };
    let given = if request.target == hidden.atoms.TARGETS {
        let mut targets = vec![hidden.atoms.TARGETS];
        targets.extend(served.iter().map(|(atom, _)| *atom));
        hidden.connection.change_property32(
            PropMode::REPLACE,
            request.requestor,
            property,
            AtomEnum::ATOM,
            &targets,
        )?;
        true
    } else if let Some((target, bytes)) = served.iter().find(|(atom, _)| *atom == request.target) {
        if bytes.len() <= limit {
            hidden
                .connection
                .change_property8(PropMode::REPLACE, request.requestor, property, *target, bytes)?;
            true
        } else if let Some(sending) = sending {
            watch_properties(hidden, request.requestor, EventMask::PROPERTY_CHANGE)?;
            let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
            hidden.connection.change_property32(
                PropMode::REPLACE,
                request.requestor,
                property,
                hidden.atoms.INCR,
                &[size],
            )?;
            // Asked again before the end: the client gave up on the pieces of the first time.
            sending.retain(|s| s.to != request.requestor || s.property != property);
            sending.push(Sending {
                to: request.requestor,
                property,
                target: *target,
                bytes: Arc::clone(bytes),
                sent: 0,
            });
            true
        } else {
            log::warn!("{} bytes do not fit one X11 request", bytes.len());
            false
        }
    } else {
        false
    };
    let notify = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: request.time,
        requestor: request.requestor,
        selection: request.selection,
        target: request.target,
        property: if given { property } else { NONE },
    };
    hidden
        .connection
        .send_event(false, request.requestor, EventMask::NO_EVENT, notify)?;
    hidden.connection.flush()?;
    Ok(())
}

pub(super) fn get() -> Result<ClipboardFiles, Error> {
    let hidden = Hidden::open()?;
    let Some(offered) = offered(&hidden)? else {
        return Ok(ClipboardFiles::default());
    };
    read(&offered, |mime| convert(&hidden, hidden.atom(mime)?))
}

pub(super) fn data(wanted: &[String]) -> Result<Option<ClipboardData>, Error> {
    let hidden = Hidden::open()?;
    let Some(offered) = offered(&hidden)? else {
        return Ok(None);
    };
    read_data(&offered, wanted, |mime| convert(&hidden, hidden.atom(mime)?))
}

/// The types the owner offers (its `TARGETS`), `None` when the clipboard has no owner.
fn offered(hidden: &Hidden) -> Result<Option<Vec<String>>, Error> {
    if hidden
        .connection
        .get_selection_owner(hidden.atoms.CLIPBOARD)?
        .reply()?
        .owner
        == NONE
    {
        return Ok(None);
    }
    let targets = convert(hidden, hidden.atoms.TARGETS)?;
    Ok(Some(
        targets
            .as_chunks::<4>()
            .0
            .iter()
            .filter_map(|word| hidden.name(u32::from_ne_bytes(*word)))
            .collect(),
    ))
}

/// Asks the owner of the clipboard for `target` and returns what it put into the property.
fn convert(hidden: &Hidden, target: Atom) -> Result<Vec<u8>, Error> {
    let (clipboard, property) = (hidden.atoms.CLIPBOARD, hidden.atoms.ZELAZO_SELECTION);
    hidden
        .connection
        .convert_selection(hidden.window, clipboard, target, property, CURRENT_TIME)?;
    hidden.connection.flush()?;
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    loop {
        match hidden.event_until(deadline)? {
            None => return Err("the X11 clipboard owner did not answer".into()),
            Some(Event::SelectionNotify(notify)) if notify.selection == clipboard => {
                if notify.property == NONE {
                    return Err("the X11 clipboard owner refused the format".into());
                }
                break;
            }
            Some(_) => {}
        }
    }
    let reply = hidden
        .connection
        .get_property(true, hidden.window, property, AtomEnum::ANY, 0, u32::MAX)?
        .reply()?;
    if reply.type_ != hidden.atoms.INCR {
        return Ok(reply.value);
    }
    hidden.connection.flush()?;
    pieces(hidden, property, deadline)
}

/// The value sent in pieces: each one is a new value of the property, deleted to ask for the next; an empty one ends.
fn pieces(hidden: &Hidden, property: Atom, mut deadline: Instant) -> Result<Vec<u8>, Error> {
    let mut value = Vec::new();
    loop {
        match hidden.event_until(deadline)? {
            None => return Err("the X11 clipboard owner stopped sending".into()),
            Some(Event::PropertyNotify(notify)) if notify.atom == property && notify.state == Property::NEW_VALUE => {
                let piece = hidden
                    .connection
                    .get_property(true, hidden.window, property, AtomEnum::ANY, 0, u32::MAX)?
                    .reply()?;
                hidden.connection.flush()?;
                if piece.value.is_empty() {
                    return Ok(value);
                }
                value.extend_from_slice(&piece.value);
                deadline = Instant::now() + ANSWER_TIMEOUT;
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use zelazo_app::ClipboardAction;

    use super::{super::offers, *};

    /// Needs an X server: `xvfb-run cargo test -p zelazo-shell x11_files -- --ignored`.
    #[test]
    #[ignore = "needs an X display"]
    fn x11_files_set_by_one_connection_are_read_by_another_with_their_cut_mark() {
        let cut = ClipboardFiles::new(
            vec![PathBuf::from("/home/a b/\u{17c}.txt"), PathBuf::from("/tmp/c")],
            ClipboardAction::Cut,
        );
        set(&offers(&cut)).unwrap();
        assert_eq!(get().unwrap(), cut);
        let copy = ClipboardFiles::new(vec![PathBuf::from("/d")], ClipboardAction::Copy);
        set(&offers(&copy)).unwrap();
        assert_eq!(get().unwrap(), copy, "the newer owner answers");
        let many: Vec<PathBuf> = (0..40_000)
            .map(|i| PathBuf::from(format!("/some/long/folder/file-{i}.txt")))
            .collect();
        let many = ClipboardFiles::new(many, ClipboardAction::Copy);
        set(&offers(&many)).unwrap();
        assert_eq!(get().unwrap(), many, "about a megabyte in one property");
        let wanted = ["image/png".to_owned(), zelazo_app::URI_LIST_MIME.to_owned()];
        let list = data(&wanted).unwrap().unwrap();
        assert_eq!(
            list.mime,
            zelazo_app::URI_LIST_MIME,
            "the first wanted type that is offered"
        );
        assert_eq!(list.bytes, many.uri_list().into_bytes());
        assert_eq!(data(&wanted[..1]).unwrap(), None);
    }

    /// Needs an X server, as the test above.
    #[test]
    #[ignore = "needs an X display"]
    fn x11_content_larger_than_a_request_goes_in_pieces_to_each_that_asks() {
        let picture: Vec<u8> = (0..20_000_000_u32).map(|i| (i % 251) as u8).collect();
        let formats = [
            ClipboardData::new("image/png", picture),
            ClipboardData::text("a picture"),
        ];
        let hidden = Hidden::open().unwrap();
        assert!(formats[0].bytes.len() > hidden.connection.maximum_request_bytes());
        set(&formats).unwrap();
        let readers: Vec<_> = (0..3)
            .map(|_| std::thread::spawn(|| data(&["image/png".to_owned()]).unwrap()))
            .collect();
        for reader in readers {
            assert!(reader.join().unwrap().as_ref() == Some(&formats[0]), "the same bytes");
        }
        assert_eq!(
            data(&[zelazo_app::TEXT_MIME.to_owned()]).unwrap().as_ref(),
            Some(&formats[1])
        );
        assert_eq!(data(&["UTF8_STRING".to_owned()]).unwrap().unwrap().bytes, b"a picture");
    }
}
