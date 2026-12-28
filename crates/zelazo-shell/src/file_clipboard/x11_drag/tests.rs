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
fn x11_drag_goes_on_when_the_window_under_it_closes_while_it_is_looked_at() {
    let drag = FileDrag {
        files: vec![PathBuf::from("/tmp/c")],
        actions: vec![DragAction::Copy],
    };
    let source = offer(&drag).unwrap();
    let closed = receiver(&source.hidden.connection, &source.atoms);
    assert_eq!(source.aware(closed).unwrap(), Some(XDND_VERSION));
    source.hidden.connection.destroy_window(closed).unwrap();
    assert_eq!(source.aware(closed).unwrap(), None);
    assert_eq!(source.child_at(closed, 150, 150).unwrap(), x11rb::NONE);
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
