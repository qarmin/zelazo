//! The application's own fonts: characters the bundled fonts lack stop showing as boxes, in this harness only.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
use zelazo_text::JETBRAINS_MONO_REGULAR;

struct Arrows;

impl App for Arrows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::text("label", "Sorted \u{2191}")
    }
}

fn boxes(h: &mut Harness<Arrows>) -> bool {
    h.diagnostics().expect("diagnostics").has(Code::MissingGlyph)
}

#[test]
fn an_added_font_draws_what_the_bundled_ones_lack_in_its_own_harness_only() {
    let mut plain = Harness::new(Arrows).size(200, 60);
    assert!(boxes(&mut plain), "Noto Sans has no arrows");

    let mut with_font = Harness::new(Arrows).size(200, 60);
    let shared = with_font.text_engine();
    assert_eq!(
        with_font.add_font(JETBRAINS_MONO_REGULAR.to_vec()).unwrap(),
        ["JetBrains Mono"]
    );
    assert!(!with_font.text_engine().same_engine(&shared), "an engine of its own");
    assert!(!boxes(&mut with_font));
    with_font.assert_clean();

    assert!(
        boxes(&mut Harness::new(Arrows).size(200, 60)),
        "other harnesses keep the bundled fonts"
    );
    with_font.add_font(b"nonsense".to_vec()).unwrap_err();
    Harness::new(Arrows)
        .font(JETBRAINS_MONO_REGULAR.to_vec())
        .size(200, 60)
        .assert_clean();
}

struct Switching(bool);

impl App for Switching {
    type Msg = bool;

    fn update(&mut self, arrow: bool) -> Task<bool> {
        self.0 = arrow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        Element::container("root").with_children([
            Element::text("plain", "Sorted"),
            Element::text("label", if self.0 { "Sorted \u{2191}" } else { "Sorted" }),
        ])
    }
}

#[test]
fn texts_checked_in_an_earlier_frame_are_reported_in_every_frame_that_shows_them() {
    let mut h = Harness::new(Switching(false)).size(200, 60);
    for arrow in [false, true, true, false, true] {
        h.send(arrow);
        assert_eq!(h.diagnostics().expect("diagnostics").has(Code::MissingGlyph), arrow);
    }
}

struct Appending(bool);

impl App for Appending {
    type Msg = bool;

    fn update(&mut self, arrow: bool) -> Task<bool> {
        self.0 = arrow;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<bool> {
        let arrow = self.0.then(|| Element::text("arrow", "\u{2191}"));
        Element::container("root").with_children([Element::text("plain", "Sorted")].into_iter().chain(arrow))
    }
}

#[test]
fn a_text_added_after_everything_checked_before_is_checked() {
    let mut h = Harness::new(Appending(false)).size(200, 60);
    for arrow in [false, true, false, true] {
        h.send(arrow);
        assert_eq!(h.diagnostics().expect("diagnostics").has(Code::MissingGlyph), arrow);
    }
}
