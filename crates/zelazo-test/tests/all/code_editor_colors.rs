//! The colors a syntax gives stay readable in the selection and on what was found.

use std::ops::Range;

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Token, tokens::color};
use zelazo_test::{DesignRules, Harness};
use zelazo_text_core::Editor;
use zelazo_theme::{Builtin, Theme};
use zelazo_widgets::{EditorInput, apply_input, code_editor};

const WORDS: [(&str, &str); 6] = [
    ("let", color::ACCENT_TEXT),
    ("Some", color::INFO),
    ("text", color::SUCCESS),
    ("12", color::WARNING),
    ("wrong", color::DANGER),
    ("// why", color::ON_SURFACE_MUTED),
];

struct Code {
    editor: Editor,
    finds: bool,
}

impl App for Code {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        let colors = |_: usize, line: &str| -> Vec<(Range<usize>, Token)> {
            WORDS
                .iter()
                .filter_map(|&(word, color)| {
                    let at = line.find(word)?;
                    Some((at..at + word.len(), Token::new(color)))
                })
                .collect()
        };
        code_editor(cx, "ed", "Code", &self.editor)
            .height(180.0)
            .colors(colors)
            .matches(if self.finds { [0..12, 12..34].into() } else { [].into() })
            .build(|input| input)
    }
}

fn harness(finds: bool) -> Harness<Code> {
    let text = "\tlet a = Some text 12 wrong // why\nlet b";
    Harness::new(Code {
        editor: Editor::new(text),
        finds,
    })
    .size(500, 200)
}

#[test]
fn every_color_is_readable_in_the_selection_of_every_theme() {
    for theme in [Builtin::Dark, Builtin::Light, Builtin::Neon, Builtin::HighContrast] {
        let mut found = harness(true).theme(Theme::builtin(theme));
        assert_eq!(
            found.design_lints(&DesignRules::desktop()).unwrap(),
            [],
            "{theme:?}, found"
        );
        let mut h = harness(false).theme(Theme::builtin(theme));
        h.focus("ed").unwrap();
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        assert_eq!(h.design_lints(&DesignRules::desktop()).unwrap(), [], "{theme:?}");
        h.assert_clean();
    }
}

#[test]
fn only_the_selected_letters_of_a_colored_word_take_the_other_color() {
    let mut h = harness(false);
    h.focus("ed").unwrap();
    for _ in 0..3 {
        h.press_key(Key::Right, Modifiers::NONE).unwrap();
    }
    h.press_key(Key::Right, Modifiers::SHIFT).unwrap();
    let line = h.node_json("ed-line-0").unwrap();
    let spans = line
        .pointer("/style/text_spans")
        .and_then(|spans| spans.as_array())
        .unwrap();
    assert_eq!(
        spans[..2],
        [
            serde_json::json!({"start": 4, "end": 6, "color": "color.accent_text"}),
            serde_json::json!({"start": 6, "end": 7, "color": "color.accent_text-selected"}),
        ]
    );
}
