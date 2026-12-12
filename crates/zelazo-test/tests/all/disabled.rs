//! A press of a disabled node by its key is refused, whether the node listens for a press or not.

use zelazo_app::{App, DispatchError, Element, Task, ViewCx};
use zelazo_ir::{Role, State};
use zelazo_test::{Harness, HarnessError};

struct Page;

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let off = State {
            disabled: true,
            ..State::default()
        };
        Element::container("page").with_children([
            Element::new("listening", Role::Button)
                .named("listening")
                .state(off.clone())
                .on_press(()),
            Element::new("silent", Role::Button).named("silent").state(off),
            Element::new("plain", Role::Button).named("plain"),
        ])
    }
}

#[test]
fn a_disabled_node_refuses_a_press_with_and_without_a_listener() {
    let mut ui = Harness::new(Page);
    assert!(!ui.is_enabled("silent").unwrap());
    assert!(ui.is_enabled("plain").unwrap());
    assert!(ui.state("listening").unwrap().disabled);
    assert!(matches!(ui.is_enabled("missing"), Err(HarnessError::NoSuchNode(_))));
    for key in ["listening", "silent"] {
        match ui.click(key) {
            Err(HarnessError::Dispatch(DispatchError::Disabled(refused))) => assert_eq!(refused.as_str(), key),
            other => panic!("{key}: {other:?}"),
        }
    }
    assert_eq!(
        ui.click("plain").unwrap(),
        None,
        "an enabled node nobody listens on takes the press"
    );
}
