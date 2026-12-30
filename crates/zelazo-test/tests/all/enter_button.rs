//! Enter in a one-line field presses the default button of the dialog or the form around it.
use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{DialogButton, ElementExt, button, column, dialog, dialog_buttons, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Typed,
    Find,
    Submit,
    Save,
    Cancel,
}

#[derive(Default)]
struct Form {
    dialog: bool,
    can_find: bool,
    submits: bool,
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let field = |key: &str| text_input(cx, key, "Field", "").build().on_input(|_| Msg::Typed);
        let query = if self.submits {
            field("query").on_submit(|_| Msg::Submit)
        } else {
            field("query")
        };
        let find = button(cx, "find", "Find").disabled(!self.can_find);
        let mut parts = vec![query, find.on_press(Msg::Find).takes_enter()];
        if self.dialog {
            let buttons = [
                (DialogButton::Cancel, Msg::Cancel),
                (DialogButton::Discard, Msg::Cancel),
                (DialogButton::Save, Msg::Save),
            ];
            let body = [field("name"), dialog_buttons(cx, "asks", None, buttons)];
            parts.push(dialog(cx, "asks", "Name", body));
        }
        column(cx, "form", Space::Md, parts)
    }
}

fn enter(form: Form, field: &str) -> KeyOutcome<Msg> {
    let mut h = Harness::new(form).size(400, 400);
    h.focus(field).expect("the field takes the focus");
    h.key(Key::Enter).expect("Enter")
}

#[test]
fn enter_in_a_field_presses_the_button_of_its_form() {
    let form = |can_find, submits| Form {
        can_find,
        submits,
        ..Form::default()
    };
    assert_eq!(enter(form(true, false), "query"), KeyOutcome::Message(Msg::Find));
    assert_eq!(enter(form(true, true), "query"), KeyOutcome::Message(Msg::Submit));
    assert_eq!(
        enter(form(false, false), "query"),
        KeyOutcome::Ignored,
        "it is disabled"
    );
}

#[test]
fn enter_in_a_dialog_accepts_it_and_never_reaches_the_page() {
    let form = Form {
        dialog: true,
        can_find: true,
        ..Form::default()
    };
    assert_eq!(enter(form, "name"), KeyOutcome::Message(Msg::Save));
}
