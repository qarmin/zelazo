//! The animation of the switch on the controls page pinned as numbers next to the tests: another duration, curve or
//! end color of the switch or of the note it fades fails here in sentences, while no picture changes at rest.

use std::path::PathBuf;

use zelazo_example_gallery::{Msg, still};
use zelazo_test::{Harness, Tape, Tolerance};

#[test]
fn the_switch_moves_as_its_stored_tape() {
    let mut h = Harness::new(still()).size(860, 620);
    h.send(Msg::Page(0));
    let tape = h.tape(&Tape::moments(16, 320), |h| h.click("toggle")).unwrap();
    assert!(!tape.tracks.is_empty(), "the switch moves nothing: {tape:#?}");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/switch.tape.json");
    if let Err(error) = tape.check_stored(&path, Tolerance::default()) {
        panic!("{error}");
    }
}
