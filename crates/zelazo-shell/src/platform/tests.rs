use std::path::PathBuf;

use super::*;

/// Needs an X server: `env -u WAYLAND_DISPLAY xvfb-run -a cargo test -p zelazo-shell x11_primary -- --ignored`.
#[cfg(all(feature = "clipboard", target_os = "linux"))]
#[test]
#[ignore = "needs an X display"]
fn x11_primary_selection_goes_between_two_connections_and_leaves_the_clipboard_alone() {
    let (mut here, mut there) = (SystemPlatform::new(), SystemPlatform::new());
    assert!(here.is_system() && there.is_system());
    here.set_clipboard_text("copied");
    here.set_primary_selection("selected");
    assert_eq!(there.primary_selection().as_deref(), Some("selected"));
    assert_eq!(there.clipboard_text().as_deref(), Some("copied"));
    there.set_primary_selection("newer");
    assert_eq!(here.primary_selection().as_deref(), Some("newer"));
}

/// Needs an X server, as the test above. More than one X11 request holds, which arboard does not send in pieces; the
/// other client is not a second `SystemPlatform`, since arboard shares its content within a process.
#[cfg(all(feature = "clipboard", target_os = "linux"))]
#[test]
#[ignore = "needs an X display"]
fn x11_text_larger_than_a_request_reaches_another_client_and_gives_way_to_a_newer_one() {
    let (mut here, mut other) = (SystemPlatform::new(), crate::file_clipboard::FileClipboard::default());
    let wanted = ["UTF8_STRING".to_owned()];
    let copied = "za\u{17c}\u{f3}\u{142}\u{107}\n".repeat(2_000_000);
    here.set_clipboard_text(&copied);
    let got = other.data(&wanted).expect("the other client gets the text");
    assert!(got.bytes == copied.as_bytes(), "the same text elsewhere");
    assert!(here.clipboard_text().as_ref() == Some(&copied), "and here");
    here.set_clipboard_text("small");
    assert_eq!(here.clipboard_text().as_deref(), Some("small"));
    assert_eq!(other.data(&wanted).unwrap().bytes, b"small");
    here.set_clipboard_text(&copied);
    assert!(other.set_data(&[ClipboardData::text("newer")]));
    assert_eq!(here.clipboard_text().as_deref(), Some("newer"));
}

/// Needs an X server, as the test above.
#[cfg(all(feature = "clipboard", target_os = "linux"))]
#[test]
#[ignore = "needs an X display"]
fn x11_text_whose_owner_pauses_between_pieces_or_that_is_not_whole_utf_8_is_pasted() {
    let mut here = SystemPlatform::new();
    for selection in [Selection::Clipboard, Selection::Primary] {
        let mut text = vec![b'a'; 1_000_000];
        crate::file_clipboard::serve_slowly(selection, text.clone().into());
        let pasted = |here: &mut SystemPlatform| match selection {
            Selection::Clipboard => here.clipboard_text(),
            Selection::Primary => here.primary_selection(),
        };
        assert_eq!(pasted(&mut here).map(|text| text.len()), Some(1_000_000));
        text.truncate(10);
        text.push(0xff);
        crate::file_clipboard::serve_slowly(selection, text.into());
        assert_eq!(pasted(&mut here).as_deref(), Some("aaaaaaaaaa\u{fffd}"));
    }
}

/// Needs an X server, as the test above.
#[cfg(all(feature = "clipboard", target_os = "linux"))]
#[test]
#[ignore = "needs an X display"]
fn x11_the_route_is_known_once_used_and_large_copies_in_a_row_leave_one_thread() {
    let mut here = SystemPlatform::new();
    assert_eq!(here.clipboard_route(), None);
    let copied = "a large text\n".repeat(1_000_000);
    for _ in 0..5 {
        here.set_clipboard_text(&copied);
    }
    assert_eq!(here.clipboard_route(), Some(ClipboardRoute::X11));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let serving = std::fs::read_dir("/proc/self/task").unwrap().filter(|task| {
        let name = task
            .as_ref()
            .map(|task| std::fs::read_to_string(task.path().join("comm")));
        name.is_ok_and(|name| name.is_ok_and(|name| name.starts_with("zelazo-clip")))
    });
    assert_eq!(serving.count(), 1);
}

#[test]
fn an_agent_on_stdio_gets_the_memory_platform_unless_asked_otherwise() {
    let socket = Control::Socket(zelazo_protocol::Endpoint::Unix(PathBuf::from("/tmp/app.sock")));
    assert!(uses_memory(PlatformKind::Auto, None, Some(&Control::Stdio)));
    assert!(!uses_memory(PlatformKind::Auto, None, None));
    assert!(!uses_memory(PlatformKind::Auto, None, Some(&socket)));
    assert!(!uses_memory(PlatformKind::System, None, Some(&Control::Stdio)));
    assert!(!uses_memory(PlatformKind::Auto, Some("system"), Some(&Control::Stdio)));
    assert!(uses_memory(PlatformKind::System, Some("memory"), None));
    assert!(uses_memory(PlatformKind::Memory, Some("other"), None));
}
