//! The system's fonts loaded only when a frame first has a text the bundled fonts lack a character of, as a window
//! does by default.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;

struct Label(&'static str);

impl App for Label {
    type Msg = &'static str;

    fn update(&mut self, text: &'static str) -> Task<&'static str> {
        self.0 = text;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<&'static str> {
        Element::container("root").child(Element::text("label", self.0))
    }
}

#[test]
fn the_system_fonts_are_loaded_by_the_first_frame_whose_text_the_bundled_ones_cannot_show() {
    // A machine without a CJK font still shows boxes after the system's fonts are loaded.
    let mut h = Harness::new(Label("plain latin"))
        .size(300, 60)
        .allow(Code::MissingGlyph);
    h.system_fonts_when_missing();
    let loaded = |h: &Harness<Label>| h.text_engine().with(|engine| engine.uses_system_fonts());
    h.display_list().expect("a frame");
    assert!(!loaded(&h), "every character is bundled: nothing is scanned");
    h.send("\u{65e5}\u{672c}\u{8a9e}");
    h.display_list().expect("a frame");
    assert!(loaded(&h), "a character no bundled font has");
    h.assert_clean();
}

/// An application that offers a language only when the fonts have its name.
struct Languages;

impl App for Languages {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let shown = match cx.can_draw("\u{65e5}\u{672c}\u{8a9e}") {
            Some(true) => "both",
            _ => "English only",
        };
        Element::container("root").child(Element::text("label", shown))
    }
}

#[test]
fn a_view_that_asks_whether_a_text_can_be_drawn_loads_the_system_fonts_for_the_answer() {
    let mut h = Harness::new(Languages).size(300, 60);
    h.system_fonts_when_missing();
    h.display_list().expect("a frame");
    assert!(h.text_engine().with(|engine| engine.uses_system_fonts()));
    assert!(h.loaded_system_fonts());
    let has = h
        .text_engine()
        .with(|engine| engine.can_draw("\u{65e5}\u{672c}\u{8a9e}"));
    assert_eq!(
        h.text("label").as_deref(),
        Some(if has { "both" } else { "English only" })
    );
    h.assert_clean();

    let mut bundled = Harness::new(Languages).size(300, 60);
    bundled.display_list().expect("a frame");
    assert_eq!(bundled.text("label").as_deref(), Some("English only"));
    assert!(!bundled.text_engine().with(|engine| engine.uses_system_fonts()));
}
