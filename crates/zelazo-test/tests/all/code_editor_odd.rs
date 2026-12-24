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

/// Every text, wrapped and not, as a test of its own: in one test they take most of the time of the whole suite.
macro_rules! draws_and_takes_every_key_and_press {
    ($($name:ident: $index:literal),* $(,)?) => {
        const TESTED: &[usize] = &[$($index),*];

        $(mod $name {
            #[test]
            fn unwrapped() {
                super::take_every_key_and_press($index, false);
            }

            #[test]
            fn wrapped() {
                super::take_every_key_and_press($index, true);
            }
        })*
    };
}

draws_and_takes_every_key_and_press! {
    nothing: 0,
    empty_lines: 1,
    one_long_word: 2,
    many_tabs: 3,
    a_long_line_of_two_directions: 4,
    lines_of_two_directions: 5,
    joined_marks: 6,
    odd_line_ends: 7,
    letters_without_spaces: 8,
}

#[test]
fn every_odd_text_has_its_tests() {
    assert!(TESTED.iter().copied().eq(0..texts().len()));
}

fn take_every_key_and_press(index: usize, wrap: bool) {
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
    let text = texts().swap_remove(index);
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
        h.focus("ed").expect("the editor");
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL] {
            for key in keys {
                h.press_key(key, modifiers).expect("a key");
                let tree = h.tree().expect("a tree");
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
        h.press_key(Key::Char('a'), Modifiers::CTRL).expect("a key");
        h.frame().expect("a frame");
        h.type_text("ed", "a\u{301}").expect("typed");
        h.frame().expect("a frame");
        h.press_key(Key::Char('z'), Modifiers::CTRL).expect("a key");
        h.frame().expect("a frame");
        assert_eq!(h.app().editor.text(), Editor::new(&text).text(), "{case}");
        h.assert_clean();
    }
}

#[test]
fn an_editor_that_opens_at_a_place_shows_it_in_the_room_it_gets() {
    let text = format!("{}\n", "word ".repeat(40)).repeat(60);
    let caret = 41 * 201 + 150;
    for (wrap, height) in [(false, None), (true, None), (false, Some(180.0)), (true, Some(180.0))] {
        let mut editor = Editor::new(&text);
        editor.set_selections(Selections::single(Selection::caret(caret)));
        let mut h = Harness::new(Opened { editor, wrap, height }).size(320, 240);
        h.focus("ed").expect("the editor");
        let (caret, editor) = (h.rect("ed-caret").expect("a caret"), h.rect("ed").expect("a box"));
        assert!(
            caret.y >= editor.y && caret.bottom() <= editor.bottom() && caret.x > editor.x && caret.x < editor.right(),
            "{caret:?} in {editor:?}, wrap {wrap}, {height:?}"
        );
        h.assert_clean();
    }
}

struct Opened {
    editor: Editor,
    wrap: bool,
    height: Option<f32>,
}

impl App for Opened {
    type Msg = EditorInput;

    fn update(&mut self, input: EditorInput) -> Task<EditorInput> {
        apply_input(&mut self.editor, input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<EditorInput> {
        let editor = code_editor(cx, "ed", "Opened", &self.editor)
            .reveal_caret(1)
            .wrap(self.wrap);
        match self.height {
            Some(height) => editor.height(height),
            None => editor,
        }
        .build(|input| input)
    }
}
