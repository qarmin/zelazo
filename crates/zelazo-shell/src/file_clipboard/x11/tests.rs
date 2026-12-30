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
    let list = data(Selection::Clipboard, &wanted).unwrap().unwrap();
    assert_eq!(
        list.mime,
        zelazo_app::URI_LIST_MIME,
        "the first wanted type that is offered"
    );
    assert_eq!(list.bytes, many.uri_list().into_bytes());
    assert_eq!(data(Selection::Clipboard, &wanted[..1]).unwrap(), None);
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
        .map(|_| std::thread::spawn(|| data(Selection::Clipboard, &["image/png".to_owned()]).unwrap()))
        .collect();
    for reader in readers {
        assert!(reader.join().unwrap().as_ref() == Some(&formats[0]), "the same bytes");
    }
    assert_eq!(
        data(Selection::Clipboard, &[zelazo_app::TEXT_MIME.to_owned()])
            .unwrap()
            .as_ref(),
        Some(&formats[1])
    );
    assert_eq!(
        data(Selection::Clipboard, &["UTF8_STRING".to_owned()])
            .unwrap()
            .unwrap()
            .bytes,
        b"a picture"
    );
}

/// Needs an X server, as the test above.
#[test]
#[ignore = "needs an X display"]
fn x11_a_slow_client_gets_all_of_a_text_another_one_replaced_and_a_stuck_one_holds_no_memory() {
    let bytes: Arc<[u8]> = vec![b'x'; 300 * PIECE].into();
    let kept = Arc::downgrade(&bytes);
    let owner = Hidden::open().unwrap();
    let served = vec![(owner.atoms.UTF8_STRING, bytes)];
    own(owner, Selection::Clipboard, served).unwrap();
    let (slow, stuck) = (Hidden::open().unwrap(), Hidden::open().unwrap());
    for client in [&slow, &stuck] {
        let atoms = client.atoms;
        client
            .connection
            .convert_selection(
                client.window,
                atoms.CLIPBOARD,
                atoms.UTF8_STRING,
                atoms.ZELAZO_SELECTION,
                CURRENT_TIME,
            )
            .unwrap();
        client.connection.sync().unwrap();
    }
    std::thread::sleep(Duration::from_millis(200));
    set(&[ClipboardData::text("newer")]).unwrap();
    let property = slow.atoms.ZELAZO_SELECTION;
    let mut got = 0;
    let mut started = false;
    loop {
        let reply = slow
            .connection
            .get_property(true, slow.window, property, AtomEnum::ANY, 0, u32::MAX)
            .unwrap()
            .reply()
            .unwrap();
        if started && reply.type_ != NONE && reply.value.is_empty() {
            break;
        }
        if started {
            got += reply.value.len();
        }
        started |= reply.type_ == slow.atoms.INCR;
        std::thread::sleep(Duration::from_millis(25));
        assert!(got > 0 || kept.strong_count() > 0, "the owner is gone");
        assert!(kept.strong_count() > 0 || got == 300 * PIECE, "cut at {got}");
    }
    assert_eq!(got, 300 * PIECE);
    std::thread::sleep(LAST_PIECES_TIMEOUT + Duration::from_millis(500));
    assert_eq!(kept.strong_count(), 0, "the stuck client holds the text");
}
