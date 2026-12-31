//! Files dragged out of the window on X11, as the source of the XDND protocol (version 5). winit holds the pointer
//! (the implicit grab of the press), so the drag runs on a thread with its own connection and a hidden window: it
//! follows the pointer by asking the server where it is, talks to the `XdndAware` window under it and serves the
//! files through the `XdndSelection` selection; the release of the button drops them.

use std::time::{Duration, Instant};

use x11rb::{
    connection::{Connection, RequestConnection},
    errors::ReplyError,
    protocol::{
        ErrorKind, Event,
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, KeyButMask, PropMode, Timestamp, Window,
        },
    },
    wrapper::ConnectionExt as _,
};
use zelazo_app::{ClipboardAction, ClipboardFiles, DragAction, DragFinish, DragOutcome, FileDrag};

use super::{Error, offers, x11::Hidden};

/// The protocol version spoken; a target of an older one (3 and up) is spoken to in its version.
const XDND_VERSION: u32 = 5;
const OLDEST_VERSION: u32 = 3;
/// How often the pointer is asked for.
const FOLLOW_STEP: Duration = Duration::from_millis(8);
/// How long a target may take to say it finished with a drop.
const FINISH_TIMEOUT: Duration = Duration::from_secs(5);
/// A drag held longer than this is given up (a lost release).
const LONGEST_DRAG: Duration = Duration::from_secs(600);
/// `XdndStatus` flag: the target takes the drop.
const ACCEPTS: u32 = 1;
/// `XdndEnter` flag: the types are in `XdndTypeList`, not only in the message.
const MORE_TYPES: u32 = 1;
/// Types an `XdndEnter` message carries itself.
const TYPES_IN_ENTER: usize = 3;
/// The deepest window tree searched for a target.
const MAX_DEPTH: usize = 32;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        XdndAware,
        XdndSelection,
        XdndEnter,
        XdndPosition,
        XdndStatus,
        XdndLeave,
        XdndDrop,
        XdndFinished,
        XdndTypeList,
        XdndActionCopy,
        XdndActionMove,
        XdndActionLink,
        ZELAZO_TIME,
    }
}

/// Starts the drag on its own thread; `finish` hears how it ended.
pub(crate) fn start(drag: FileDrag, finish: DragFinish) {
    let spawned = std::thread::Builder::new()
        .name("zelazo-file-drag".to_owned())
        .spawn(move || {
            let outcome = run(&drag).unwrap_or_else(|error| {
                log::warn!("file drag: {error}");
                DragOutcome::Cancelled
            });
            finish(outcome);
        });
    if let Err(error) = spawned {
        log::warn!("file drag: {error}");
    }
}

/// The window that takes the drop and the protocol version it speaks.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: Window,
    version: u32,
}

/// What the current target last answered.
#[derive(Clone, Copy, Default)]
struct Status {
    waiting: bool,
    accepted: bool,
    action: Atom,
}

struct Source {
    hidden: Hidden,
    atoms: Atoms,
    root: Window,
    /// (atom, bytes) of every offered type, the URI list first.
    served: super::x11::Served,
    limit: usize,
    time: Timestamp,
    asked: Atom,
}

fn run(drag: &FileDrag) -> Result<DragOutcome, Error> {
    offer(drag)?.follow()
}

/// Takes the selection of a drag with the files of `drag`.
fn offer(drag: &FileDrag) -> Result<Source, Error> {
    let hidden = Hidden::open()?;
    let atoms = Atoms::new(&hidden.connection)?.reply()?;
    let root = hidden.connection.setup().roots.first().ok_or("no X11 screen")?.root;
    let files = ClipboardFiles::new(drag.files.clone(), ClipboardAction::Copy);
    let mut served = Vec::new();
    let mut offered = offers(&files);
    offered.sort_by_key(|offer| offer.mime != zelazo_app::URI_LIST_MIME);
    for offer in offered {
        served.push((hidden.atom(&offer.mime)?, offer.bytes.into()));
    }
    let limit = hidden
        .connection
        .maximum_request_bytes()
        .saturating_sub(super::x11::REQUEST_HEADER);
    let time = server_time(&hidden, atoms.ZELAZO_TIME)?;
    let types: Vec<Atom> = served.iter().map(|(atom, _)| *atom).collect();
    hidden.connection.change_property32(
        PropMode::REPLACE,
        hidden.window,
        atoms.XdndTypeList,
        AtomEnum::ATOM,
        &types,
    )?;
    hidden
        .connection
        .set_selection_owner(hidden.window, atoms.XdndSelection, time)?;
    let asked = action_atom(&atoms, drag.preferred());
    Ok(Source {
        hidden,
        atoms,
        root,
        served,
        limit,
        time,
        asked,
    })
}

impl Source {
    /// Follows the pointer from target to target until the button is released.
    fn follow(&self) -> Result<DragOutcome, Error> {
        let started = Instant::now();
        let mut target: Option<Target> = None;
        let mut status = Status::default();
        let mut sent_at: Option<(i16, i16)> = None;
        loop {
            while let Some(event) = self.hidden.connection.poll_for_event()? {
                self.handle(&event, target, &mut status)?;
            }
            let pointer = self.hidden.connection.query_pointer(self.root)?.reply()?;
            let held = u16::from(pointer.mask) & u16::from(KeyButMask::BUTTON1) != 0;
            if !held || started.elapsed() > LONGEST_DRAG {
                return self.release(target, status, held);
            }
            let under = self.target_at(pointer.root_x, pointer.root_y)?;
            if under != target {
                if let Some(old) = target {
                    self.send(old, self.atoms.XdndLeave, [0, 0, 0, 0])?;
                }
                if let Some(new) = under {
                    self.enter(new)?;
                }
                target = under;
                status = Status::default();
                sent_at = None;
            }
            let at = (pointer.root_x, pointer.root_y);
            if let Some(current) = target
                && !status.waiting
                && sent_at != Some(at)
            {
                let place = (u32::from(at.0 as u16) << 16) | u32::from(at.1 as u16);
                self.send(current, self.atoms.XdndPosition, [0, place, self.time, self.asked])?;
                status.waiting = true;
                sent_at = Some(at);
            }
            self.hidden.connection.flush()?;
            std::thread::sleep(FOLLOW_STEP);
        }
    }

    /// The button came up (or the drag ran too long, `held`): drop on a target that accepted, else leave it.
    fn release(&self, target: Option<Target>, mut status: Status, held: bool) -> Result<DragOutcome, Error> {
        let Some(target) = target else {
            return Ok(DragOutcome::Cancelled);
        };
        // The answer to the last position may still be on its way.
        let deadline = Instant::now() + FINISH_TIMEOUT;
        while status.waiting && !held && Instant::now() < deadline {
            match self.hidden.event_until(deadline)? {
                Some(event) => self.handle(&event, Some(target), &mut status)?,
                None => break,
            }
        }
        if held || !status.accepted {
            self.send(target, self.atoms.XdndLeave, [0, 0, 0, 0])?;
            self.hidden.connection.flush()?;
            return Ok(DragOutcome::Cancelled);
        }
        self.send(target, self.atoms.XdndDrop, [0, self.time, 0, 0])?;
        self.hidden.connection.flush()?;
        let mut action = status.action;
        while let Some(event) = self.hidden.event_until(deadline)? {
            if let Event::ClientMessage(message) = &event
                && message.type_ == self.atoms.XdndFinished
                && message.data.as_data32()[0] == target.window
            {
                let data = message.data.as_data32();
                // Version 5 says whether it worked and what it did; older targets only that they are done.
                if target.version >= XDND_VERSION {
                    if data[1] & ACCEPTS == 0 {
                        return Ok(DragOutcome::Cancelled);
                    }
                    if data[2] != 0 {
                        action = data[2];
                    }
                }
                return Ok(DragOutcome::Dropped(self.action_of(action)));
            }
            self.handle(&event, Some(target), &mut status)?;
        }
        Ok(DragOutcome::Cancelled)
    }

    fn handle(&self, event: &Event, target: Option<Target>, status: &mut Status) -> Result<(), Error> {
        match event {
            Event::SelectionRequest(request) if request.selection == self.atoms.XdndSelection => {
                super::x11::answer(&self.hidden, &self.served, self.limit, request, None)?;
            }
            Event::ClientMessage(message) if message.type_ == self.atoms.XdndStatus => {
                let data = message.data.as_data32();
                if target.is_some_and(|target| target.window == data[0]) {
                    status.waiting = false;
                    status.accepted = data[1] & ACCEPTS != 0;
                    status.action = data[4];
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn enter(&self, target: Target) -> Result<(), Error> {
        let version = target.version.min(XDND_VERSION);
        let mut data = [version << 24, 0, 0, 0];
        if self.served.len() > TYPES_IN_ENTER {
            data[0] |= MORE_TYPES;
        }
        for (slot, (atom, _)) in data[1..].iter_mut().zip(&self.served) {
            *slot = *atom;
        }
        self.send(target, self.atoms.XdndEnter, data)
    }

    /// A client message of the protocol to `target`: the source window, then `data`.
    fn send(&self, target: Target, kind: Atom, data: [u32; 4]) -> Result<(), Error> {
        let message = ClientMessageEvent::new(
            32,
            target.window,
            kind,
            [self.hidden.window, data[0], data[1], data[2], data[3]],
        );
        self.hidden
            .connection
            .send_event(false, target.window, EventMask::NO_EVENT, message)?;
        Ok(())
    }

    /// The innermost-first search the protocol asks for: the top-level window under the point that is `XdndAware`
    /// (window managers put clients into frames, so the frames are searched down to the client).
    fn target_at(&self, x: i16, y: i16) -> Result<Option<Target>, Error> {
        let mut window = self.root;
        for _ in 0..MAX_DEPTH {
            let child = self.child_at(window, x, y)?;
            if child == x11rb::NONE || child == self.hidden.window {
                return Ok(None);
            }
            if let Some(version) = self.aware(child)? {
                return Ok(Some(Target { window: child, version }));
            }
            window = child;
        }
        Ok(None)
    }

    fn child_at(&self, window: Window, x: i16, y: i16) -> Result<Window, Error> {
        let asked = self.hidden.connection.translate_coordinates(self.root, window, x, y)?;
        Ok(unless_closed(asked.reply())?.map_or(x11rb::NONE, |reply| reply.child))
    }

    /// The XDND version a window speaks, `None` when it takes no drops or speaks one too old.
    fn aware(&self, window: Window) -> Result<Option<u32>, Error> {
        let asked = self
            .hidden
            .connection
            .get_property(false, window, self.atoms.XdndAware, AtomEnum::ATOM, 0, 1)?;
        let reply = unless_closed(asked.reply())?;
        Ok(reply
            .and_then(|reply| reply.value32()?.next())
            .filter(|&version| version >= OLDEST_VERSION))
    }

    fn action_of(&self, atom: Atom) -> DragAction {
        if atom == self.atoms.XdndActionMove {
            DragAction::Move
        } else if atom == self.atoms.XdndActionLink {
            DragAction::Link
        } else {
            DragAction::Copy
        }
    }
}

/// What the server said of a window of another application, `None` when that has closed it meanwhile.
fn unless_closed<T>(reply: Result<T, ReplyError>) -> Result<Option<T>, Error> {
    match reply {
        Ok(reply) => Ok(Some(reply)),
        Err(ReplyError::X11Error(error)) if error.error_kind == ErrorKind::Window => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn action_atom(atoms: &Atoms, action: DragAction) -> Atom {
    match action {
        DragAction::Copy => atoms.XdndActionCopy,
        DragAction::Move => atoms.XdndActionMove,
        DragAction::Link => atoms.XdndActionLink,
    }
}

/// A timestamp of the server, from the notification of an empty change to a property of the hidden window: the
/// protocol wants a real time for the selection, not `CurrentTime`.
fn server_time(hidden: &Hidden, property: Atom) -> Result<Timestamp, Error> {
    hidden
        .connection
        .change_property8(PropMode::APPEND, hidden.window, property, AtomEnum::STRING, &[])?;
    hidden.connection.flush()?;
    let deadline = Instant::now() + FINISH_TIMEOUT;
    while let Some(event) = hidden.event_until(deadline)? {
        if let Event::PropertyNotify(notify) = event
            && notify.atom == property
        {
            return Ok(notify.time);
        }
    }
    Err("the X server sent no time".into())
}

#[cfg(test)]
mod tests;
