//! Files dragged out of the window on X11, as the source of the XDND protocol (version 5). winit holds the pointer
//! (the implicit grab of the press), so the drag runs on a thread with its own connection and a hidden window: it
//! follows the pointer by asking the server where it is, talks to the `XdndAware` window under it and serves the
//! files through the `XdndSelection` selection; the release of the button drops them.

use std::time::{Duration, Instant};

use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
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
    served: Vec<(Atom, Vec<u8>)>,
    limit: usize,
    time: Timestamp,
    asked: Atom,
}

fn run(drag: &FileDrag) -> Result<DragOutcome, Error> {
    let hidden = Hidden::open()?;
    let atoms = Atoms::new(&hidden.connection)?.reply()?;
    let root = hidden.connection.setup().roots.first().ok_or("no X11 screen")?.root;
    let files = ClipboardFiles::new(drag.files.clone(), ClipboardAction::Copy);
    let mut served = Vec::new();
    let mut offered: Vec<(&str, Vec<u8>)> = offers(&files);
    offered.sort_by_key(|(mime, _)| *mime != zelazo_app::URI_LIST_MIME);
    for (mime, bytes) in offered {
        served.push((hidden.atom(mime)?, bytes));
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
    let source = Source {
        hidden,
        atoms,
        root,
        served,
        limit,
        time,
        asked,
    };
    source.follow()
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
                super::x11::answer(&self.hidden, &self.served, self.limit, request)?;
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
            let child = self
                .hidden
                .connection
                .translate_coordinates(self.root, window, x, y)?
                .reply()?
                .child;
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

    /// The XDND version a window speaks, `None` when it takes no drops or speaks one too old.
    fn aware(&self, window: Window) -> Result<Option<u32>, Error> {
        let reply = self
            .hidden
            .connection
            .get_property(false, window, self.atoms.XdndAware, AtomEnum::ATOM, 0, 1)?
            .reply()?;
        Ok(reply
            .value32()
            .and_then(|mut values| values.next())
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
mod tests {
    use std::{path::PathBuf, sync::mpsc};

    use x11rb::{
        COPY_DEPTH_FROM_PARENT, CURRENT_TIME,
        protocol::{
            xproto::{CreateWindowAux, WindowClass},
            xtest::ConnectionExt as _,
        },
        rust_connection::RustConnection,
    };

    use super::*;

    const MOTION: u8 = 6;
    const PRESS: u8 = 4;
    const RELEASE: u8 = 5;
    const LEFT: u8 = 1;
    const WAIT: Duration = Duration::from_secs(5);

    fn fake(connection: &RustConnection, kind: u8, detail: u8, at: (i16, i16)) {
        let root = connection.setup().roots[0].root;
        connection
            .xtest_fake_input(kind, detail, CURRENT_TIME, root, at.0, at.1, 0)
            .unwrap();
        connection.sync().unwrap();
    }

    /// A window at (100, 100), 200 px square, that takes drops of `XDND_VERSION`.
    fn receiver(connection: &RustConnection, atoms: &Atoms) -> Window {
        let root = connection.setup().roots[0].root;
        let window = connection.generate_id().unwrap();
        let aux = CreateWindowAux::new()
            .override_redirect(1)
            .event_mask(EventMask::PROPERTY_CHANGE);
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                100,
                100,
                200,
                200,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &aux,
            )
            .unwrap();
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                atoms.XdndAware,
                AtomEnum::ATOM,
                &[XDND_VERSION],
            )
            .unwrap();
        connection.map_window(window).unwrap();
        connection.sync().unwrap();
        window
    }

    fn reply(connection: &RustConnection, to: Window, from: Window, kind: Atom, data: [u32; 4]) {
        let message = ClientMessageEvent::new(32, to, kind, [from, data[0], data[1], data[2], data[3]]);
        connection.send_event(false, to, EventMask::NO_EVENT, message).unwrap();
        connection.flush().unwrap();
    }

    fn drag_of(files: &[&str]) -> (FileDrag, mpsc::Receiver<DragOutcome>) {
        let drag = FileDrag {
            files: files.iter().map(PathBuf::from).collect(),
            actions: vec![DragAction::Move, DragAction::Copy],
        };
        let (sender, outcome) = mpsc::channel();
        start(drag.clone(), Box::new(move |ended| sender.send(ended).unwrap()));
        (drag, outcome)
    }

    /// Needs an X server: `xvfb-run -a cargo test -p zelazo-shell x11_drag -- --ignored --test-threads 1`.
    #[test]
    #[ignore = "needs an X display"]
    fn x11_drag_drops_the_files_on_an_aware_window_that_takes_them() {
        let (connection, _) = RustConnection::connect(None).unwrap();
        let atoms = Atoms::new(&connection).unwrap().reply().unwrap();
        let uri_list = connection
            .intern_atom(false, zelazo_app::URI_LIST_MIME.as_bytes())
            .unwrap()
            .reply()
            .unwrap()
            .atom;
        let window = receiver(&connection, &atoms);
        fake(&connection, MOTION, 0, (10, 10));
        fake(&connection, PRESS, LEFT, (10, 10));
        let (drag, outcome) = drag_of(&["/home/a b/\u{17c}.txt", "/tmp/c"]);
        std::thread::sleep(Duration::from_millis(100));
        fake(&connection, MOTION, 0, (150, 150));
        let deadline = Instant::now() + WAIT;
        let (mut offered, mut asked, mut source, mut got) = (Vec::new(), 0, 0, None);
        while got.is_none() && Instant::now() < deadline {
            let Some(event) = connection.poll_for_event().unwrap() else {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            };
            match event {
                Event::ClientMessage(message) if message.type_ == atoms.XdndEnter => {
                    let data = message.data.as_data32();
                    source = data[0];
                    assert_eq!(data[1] >> 24, XDND_VERSION);
                    offered = data[2..].to_vec();
                }
                Event::ClientMessage(message) if message.type_ == atoms.XdndPosition => {
                    let data = message.data.as_data32();
                    assert_eq!((data[2] >> 16, data[2] & 0xFFFF), (150, 150));
                    asked = data[4];
                    reply(&connection, source, window, atoms.XdndStatus, [ACCEPTS, 0, 0, asked]);
                    fake(&connection, RELEASE, LEFT, (150, 150));
                }
                Event::ClientMessage(message) if message.type_ == atoms.XdndDrop => {
                    let time = message.data.as_data32()[2];
                    connection
                        .convert_selection(window, atoms.XdndSelection, uri_list, atoms.ZELAZO_TIME, time)
                        .unwrap();
                    connection.flush().unwrap();
                }
                Event::SelectionNotify(notify) => {
                    let property = connection
                        .get_property(true, window, notify.property, AtomEnum::ANY, 0, u32::MAX / 4)
                        .unwrap()
                        .reply()
                        .unwrap();
                    got = Some(property.value);
                    reply(&connection, source, window, atoms.XdndFinished, [ACCEPTS, asked, 0, 0]);
                }
                _ => {}
            }
        }
        assert_eq!(offered[0], uri_list, "the URI list is offered first");
        assert_eq!(asked, atoms.XdndActionMove, "the preferred action is asked for");
        let files = ClipboardFiles::new(drag.files, ClipboardAction::Copy);
        assert_eq!(got.unwrap(), files.uri_list().into_bytes());
        assert_eq!(
            outcome.recv_timeout(WAIT).unwrap(),
            DragOutcome::Dropped(DragAction::Move)
        );
        connection.destroy_window(window).unwrap();
        connection.sync().unwrap();
    }

    #[test]
    #[ignore = "needs an X display"]
    fn x11_drag_released_over_nothing_that_takes_files_is_cancelled() {
        let (connection, _) = RustConnection::connect(None).unwrap();
        fake(&connection, MOTION, 0, (700, 500));
        fake(&connection, PRESS, LEFT, (700, 500));
        let (_, outcome) = drag_of(&["/tmp/c"]);
        std::thread::sleep(Duration::from_millis(100));
        fake(&connection, MOTION, 0, (710, 520));
        fake(&connection, RELEASE, LEFT, (710, 520));
        assert_eq!(outcome.recv_timeout(WAIT).unwrap(), DragOutcome::Cancelled);
    }
}
