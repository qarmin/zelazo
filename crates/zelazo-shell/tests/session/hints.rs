//! The tooltip of a label, which hears nothing of the pointer itself, in a window.

use zelazo_app::{App, Element, Space, TOOLTIP_DELAY_MS, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{column, label, with_tooltip};

struct Labels;

impl App for Labels {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let word = with_tooltip(cx, "word", label("word", "Word"), "What it means");
        column(cx, "page", Space::Md, [word, label("other", "Other")])
    }
}

fn shows(session: &Session<Labels>) -> bool {
    session
        .harness()
        .runtime()
        .node()
        .find(&"word-tooltip".into())
        .is_some()
}

#[test]
fn a_label_shows_its_tooltip_to_a_resting_pointer_until_it_leaves_the_window() {
    let mut session = Session::new(Server::new(Harness::new(Labels).size(300, 200).incremental()));
    session.paint().unwrap();
    let word = session.harness_mut().rect("word").unwrap();
    let at = (word.x + 4.0, word.y + 4.0);
    session.set_time(1_000);
    session.pointer_moved(at.0, at.1);
    session.paint().unwrap();
    session.set_time(1_400);
    session.pointer_moved(at.0 + 1.0, at.1);
    assert!(!session.needs_frame(), "a move on the way costs no frame");
    session.set_time(1_000 + TOOLTIP_DELAY_MS);
    session.deliver_tasks();
    session.paint().unwrap();
    assert!(!shows(&session), "it moved since");
    assert_eq!(session.next_timer_ms(), Some(1_400 + TOOLTIP_DELAY_MS));
    session.set_time(1_400 + TOOLTIP_DELAY_MS);
    session.deliver_tasks();
    assert!(session.needs_frame());
    session.paint().unwrap();
    assert!(shows(&session));
    session.pointer_left();
    session.paint().unwrap();
    assert!(!shows(&session));
    assert_eq!(session.harness().runtime().next_timer_ms(), None);
}
