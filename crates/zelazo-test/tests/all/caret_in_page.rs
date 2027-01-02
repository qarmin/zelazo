//! A text taller than the page that scrolls it: the page goes along with the caret that the keys move out of sight.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, NodeKey, Overflow, Size};
use zelazo_test::Harness;
use zelazo_text_core::Editor;
use zelazo_widgets::{EditorInput, ElementExt, Span, apply_input, code_editor, selectable_text, text_area};

const VIEW: f32 = 200.0;
/// Of the fields, higher than their text.
const HEIGHT: f32 = 2000.0;
const LINES: usize = 60;

#[derive(Clone, Debug)]
enum Msg {
    Note(String),
    Code(EditorInput),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shown {
    Note,
    Article,
    Code,
}

const SHOWN: [Shown; 3] = [Shown::Note, Shown::Article, Shown::Code];

struct Page {
    shown: Shown,
    text: String,
    editor: Editor,
    reveal: u64,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Note(text) => self.text = text,
            Msg::Code(input) => {
                apply_input(&mut self.editor, input);
                self.reveal += 1;
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let text = match self.shown {
            Shown::Note => text_area(cx, "text", "Note", self.text.clone())
                .build()
                .map_node(|mut node| {
                    node.layout.size = Size {
                        width: Dimension::Px(280.0),
                        height: Dimension::Px(HEIGHT),
                    };
                    node.layout.shrink = 0.0;
                    node
                })
                .on_input(Msg::Note),
            Shown::Code => code_editor(cx, "text", "Code", &self.editor)
                .height(HEIGHT)
                .reveal_caret(self.reveal)
                .build(Msg::Code)
                .map_node(|mut node| {
                    node.layout.shrink = 0.0;
                    node
                }),
            Shown::Article => selectable_text(cx, "text", &[Span::plain(self.text.clone())]),
        };
        Element::container("view")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(300.0),
                    height: Dimension::Px(VIEW),
                },
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .child(text)
    }
}

fn page(shown: Shown) -> Harness<Page> {
    let lines: Vec<String> = (0..LINES).map(|line| format!("line {line}")).collect();
    let mut h = Harness::new(Page {
        shown,
        text: lines.join("\n"),
        editor: Editor::new(&lines.join("\n")),
        reveal: 0,
    })
    .size(320, 260);
    h.frame().expect("the harness takes it");
    h.click((60.0, 30.0)).expect("the harness takes it");
    h
}

fn scrolled(h: &Harness<Page>) -> f64 {
    let scroll = &h.runtime().ui().scroll;
    scroll.get(&NodeKey::from("view")).map_or(0.0, |at| at.y)
}

#[test]
fn the_page_goes_along_with_the_end_of_a_selection() {
    for shown in SHOWN {
        let mut h = page(shown);
        assert_eq!(scrolled(&h), 0.0);
        let mut before = 0.0;
        for _ in 0..30 {
            h.press_key(Key::Down, Modifiers::SHIFT).unwrap();
            h.frame().unwrap();
            let now = scrolled(&h);
            assert!(now - before < 30.0, "{shown:?}: by a line at a time");
            before = now;
        }
        assert!(before > 300.0, "{shown:?}: {before}");
        h.assert_clean();
    }
}

#[test]
fn the_page_shows_what_is_typed() {
    for shown in [Shown::Note, Shown::Code] {
        let mut h = page(shown);
        h.press_key(Key::End, Modifiers::CTRL).unwrap();
        h.frame().unwrap();
        let end = scrolled(&h);
        assert!(end > 600.0, "{shown:?}: {end}");
        h.scroll("view", 0.0, -5000.0).unwrap();
        h.press_key(Key::Char('c'), Modifiers::CTRL).unwrap();
        h.frame().unwrap();
        assert_eq!(
            scrolled(&h),
            0.0,
            "{shown:?}: the user looks elsewhere and no caret moves"
        );
        h.type_text("text", "x").unwrap();
        h.frame().unwrap();
        assert_eq!(scrolled(&h), end, "{shown:?}");
        h.assert_clean();
    }
}

#[test]
fn selecting_all_leaves_the_page_where_it_is() {
    for shown in SHOWN {
        let mut h = page(shown);
        h.press_key(Key::Char('a'), Modifiers::CTRL).unwrap();
        h.frame().unwrap();
        assert_eq!(scrolled(&h), 0.0, "{shown:?}");
    }
}
