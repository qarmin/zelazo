//! An application that changes its language: Han characters are drawn with the shapes of the new one, in every window.

use zelazo_app::{App, Element, Task, ViewCx, WindowSpec};
use zelazo_ir::WindowId;
use zelazo_test::Harness;

/// Families for Japanese, Korean, Simplified and Traditional Chinese and Hong Kong with two characters each.
const REGIONS: &[u8] = include_bytes!("../../../zelazo-text/tests/fonts/NotoSansCJK-Partial.ttc");
const STRAIGHT: &str = "\u{76f4} 1";
const SIDE: WindowId = WindowId(1);

struct Translated(Option<&'static str>);

impl App for Translated {
    type Msg = Option<&'static str>;

    fn update(&mut self, language: Self::Msg) -> Task<Self::Msg> {
        self.0 = language;
        Task::none()
    }

    fn language(&self) -> Option<String> {
        self.0.map(str::to_owned)
    }

    fn view(&self, _: &ViewCx) -> Element<Self::Msg> {
        Element::text("label", STRAIGHT)
    }

    fn windows(&self) -> Vec<WindowSpec> {
        vec![WindowSpec::new(SIDE, "Side", 120, 40)]
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Self::Msg> {
        Element::text("label", STRAIGHT)
    }
}

fn opened(language: Option<&'static str>) -> Harness<Translated> {
    Harness::new(Translated(language)).size(120, 40).font(REGIONS.to_vec())
}

#[test]
fn han_characters_follow_the_language_in_every_window() {
    let japanese = opened(Some("ja")).png().unwrap();
    let chinese = opened(Some("zh-CN")).png().unwrap();
    assert_ne!(japanese, chinese);

    let mut h = opened(Some("ja"));
    assert_eq!(h.png().unwrap(), japanese);
    assert!(h.select_window(SIDE));
    assert_eq!(h.png().unwrap(), japanese);

    h.send(Some("zh-CN"));
    assert_eq!(h.png().unwrap(), chinese);
    assert!(h.select_window(WindowId::MAIN));
    assert_eq!(h.png().unwrap(), chinese);

    // Drawn by the other window's frame, which met the new language first.
    h.send(Some("ja"));
    assert_eq!(h.png().unwrap(), japanese);
    assert!(h.select_window(SIDE));
    assert_eq!(h.png().unwrap(), japanese);
    h.assert_clean();
}

#[test]
fn a_language_without_han_characters_keeps_the_engine_all_harnesses_share() {
    let mut polish = Harness::new(Translated(Some("pl"))).size(120, 40);
    let before = polish.text_engine();
    polish.display_list().unwrap();
    assert!(polish.text_engine().same_engine(&before));
}
