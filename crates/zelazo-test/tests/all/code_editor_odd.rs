//! Editors and areas given texts and windows an application did not think of, and everything a user can press.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Code, Token};
use zelazo_test::Harness;
use zelazo_text_core::{Editor, Selection, Selections};
use zelazo_widgets::{EditorInput, apply_input, code_editor};

struct Odd {
    editor: Editor,
    reveal: u64,
    wrap: bool,
    tab_width: usize,
    height: f32,
}

impl App for Odd {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        self.reveal += 1;
        Task::none()
    }

    #[expect(clippy::reversed_empty_ranges, reason = "a range an application got wrong")]
    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        code_editor(cx, "ed", "Odd", &self.editor)
            .height(self.height)
            .tab_width(self.tab_width)
            .reveal_caret(self.reveal)
            .wrap(self.wrap)
            .matches([0..2, 9..4, 1..usize::MAX].into())
            .colors(|_, _| {
                let color = || Token::new("color.info");
                vec![(0..1, color()), (5..2, color()), (2..99, color())]
            })
            .build(|input| input)
    }
}

fn texts() -> Vec<String> {
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    vec![
        String::new(),
        "\n\n\n".to_owned(),
        "x".repeat(5000),
        "word\t".repeat(1000),
        format!("\t{hebrew} ab").repeat(400),
        format!("{hebrew}\n{hebrew} abc {hebrew}\nabc"),
        "e\u{301}\u{301}\u{301} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{202e}abc".to_owned(),
        "a\nb\r\n\tc\0d\re\u{2028}f".to_owned(),
        "\u{65e5}\u{672c}\u{8a9e}".repeat(100),
    ]
}

#[test]
fn odd_texts_in_odd_editors_draw_and_take_every_key_and_press() {
    let keys = [
        Key::End,
        Key::Right,
        Key::Down,
        Key::PageDown,
        Key::Up,
        Key::Left,
        Key::Home,
        Key::PageUp,
    ];
    for (index, text) in texts().into_iter().enumerate() {
        for wrap in [false, true] {
            for (size, height, tab_width) in [((20, 20), 0.0, 1), ((60, 80), 60.0, 0), ((480, 240), 180.0, 200)] {
                let case = format!("text {index}, wrap {wrap}, {size:?}");
                let mut editor = Editor::new(&text);
                editor.set_selections(Selections::single(Selection::caret(0)));
                let app = Odd {
                    editor,
                    reveal: 0,
                    wrap,
                    tab_width,
                    height,
                };
                let allowed = [Code::MissingGlyph, Code::ContentOverflows];
                let mut h = allowed
                    .into_iter()
                    .fold(Harness::new(app).size(size.0, size.1).scale(1.25), Harness::allow);
                h.focus("ed").unwrap();
                for modifiers in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL] {
                    for key in keys {
                        h.press_key(key, modifiers).unwrap();
                        let tree = h.tree().unwrap();
                        for node in &tree.nodes {
                            let rect = node.rect;
                            let sides = [rect.x, rect.y, rect.width, rect.height];
                            assert!(
                                sides.iter().all(|side| side.is_finite()) && rect.width >= 0.0 && rect.height >= 0.0,
                                "{case}, {key:?}: {} {rect:?}",
                                node.key
                            );
                        }
                    }
                }
                h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
                h.frame().unwrap();
                h.type_text("ed", "a\u{301}").unwrap();
                h.frame().unwrap();
                h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
                h.frame().unwrap();
                assert_eq!(h.app().editor.text(), Editor::new(&text).text(), "{case}");
                h.assert_clean();
            }
        }
    }
}
