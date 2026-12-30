use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_film::{Production, Script};
use zelazo_test::Harness;
use zelazo_widgets::{ElementExt, text_input};

const FIELD: &str = "name";

struct Form {
    text: String,
    submitted: Arc<Mutex<Vec<String>>>,
}

#[derive(Clone, Debug)]
enum FormMsg {
    Edited(String),
    Submitted(String),
}

impl App for Form {
    type Msg = FormMsg;

    fn update(&mut self, msg: FormMsg) -> Task<FormMsg> {
        match msg {
            FormMsg::Edited(text) => self.text = text,
            FormMsg::Submitted(text) => self.submitted.lock().unwrap_or_else(PoisonError::into_inner).push(text),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<FormMsg> {
        text_input(cx, FIELD, "Name", self.text.clone())
            .build()
            .on_input(FormMsg::Edited)
            .on_submit(|text| FormMsg::Submitted(text.to_owned()))
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum NoAction {
    Nothing,
}

struct Forms(Arc<Mutex<Vec<String>>>);

impl Production for Forms {
    type App = Form;
    type Variant = ();
    type Action = NoAction;
    type Stage = ();

    fn harness(&self, _: Option<&()>) -> Result<(Harness<Form>, ()), String> {
        let form = Form {
            text: String::new(),
            submitted: Arc::clone(&self.0),
        };
        Ok((Harness::new(form).size(240, 80), ()))
    }

    fn act(&self, _: &mut Harness<Form>, (): &mut (), NoAction::Nothing: &NoAction) -> Result<(), String> {
        Ok(())
    }
}

const SCRIPT: &str = r#"
format = 1
fps = 10
hold_ms = 100

[[film]]
file = "form.mp4"

[[step]]
at_ms = 0
action = "type"
target = "name"
text = "first"

[[step]]
at_ms = 100
action = "replace"
target = "name"
text = "second"

[[step]]
at_ms = 200
action = "key"
chord = "Enter"
"#;

fn script(text: &str) -> Script<(), NoAction> {
    Script::parse(text).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_field_is_replaced_and_a_key_is_pressed() {
    let submitted = Arc::default();
    zelazo_film::check(&Forms(Arc::clone(&submitted)), &script(SCRIPT)).unwrap();
    assert_eq!(*submitted.lock().unwrap_or_else(PoisonError::into_inner), ["second"]);
}

#[test]
fn a_key_that_does_not_exist_is_refused_when_the_script_is_read() {
    let broken = SCRIPT.replace("\"Enter\"", "\"Ctrl+Nonsense\"");
    let error = Script::<(), NoAction>::parse(&broken).unwrap_err();
    assert!(error.to_string().contains("Nonsense"), "{error}");
}
