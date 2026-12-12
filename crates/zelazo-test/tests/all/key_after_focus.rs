//! A key pressed right after the focus moved meets the view built for the new focus: a shortcut a view offers only
//! while a node has the focus is heard without a frame in between.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::Role;
use zelazo_test::{Harness, KeyOutcome};

#[derive(Default)]
struct Editor {
    saved: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
}

impl App for Editor {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Save => self.saved += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let editing = cx.focused().is_some_and(|focused| focused.key == "field");
        let field = Element::new("field", Role::Button).named("Field").on_press(Msg::Save);
        let root = Element::container("root").child(field);
        if editing {
            root.on_shortcut(|key, modifiers| (key == Key::Char('s') && modifiers.ctrl).then_some(Msg::Save))
        } else {
            root
        }
    }
}

#[test]
fn a_shortcut_offered_only_while_a_node_has_the_focus_is_heard_right_after_the_focus_moves() {
    let mut h = Harness::new(Editor::default()).size(200, 100);
    h.frame().unwrap();
    h.focus("field").unwrap();
    let outcome = h.press_key(Key::Char('s'), Modifiers::CTRL).unwrap();
    assert_eq!(outcome, KeyOutcome::Message(Msg::Save));
    assert_eq!(h.app().saved, 1);
    h.assert_clean();
}
