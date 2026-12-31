//! A drag taken apart into its steps, to be looked at half way.

use serde_json::json;
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_test::Harness;
use zelazo_widgets::{ListInput, ListOutcome, ListState, RowsMoved, label, virtual_list};

#[derive(Default)]
struct Rows(ListState, Vec<RowsMoved>);

impl App for Rows {
    type Msg = ListInput;

    fn update(&mut self, input: ListInput) -> Task<ListInput> {
        let moved = match self.0.apply(input) {
            ListOutcome::Moved(moved) => Some(moved),
            _ => None,
        };
        self.1.extend(moved);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ListInput> {
        virtual_list(cx, "rows", "Rows", 5, 24.0).reorderable(true).build_many(
            &self.0,
            |at| label(&format!("row-{at}"), format!("Row {at}")),
            |input| input,
        )
    }
}

fn input(server: &mut Server<Rows>, action: &str, target: &str) {
    let params = json!({"action": action, "target": {"key": target}});
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": "input", "params": params}).to_string();
    let answer = server.handle_line(&line).expect("an answer");
    assert!(!answer.contains("error"), "{answer}");
}

/// How many pieces of the list are carried, and how many moves were made.
fn state(server: &Server<Rows>) -> (usize, usize) {
    let Rows(list, moves) = server.harness().app();
    (list.carried().len(), moves.len())
}

#[test]
fn a_drag_stays_half_way_until_the_button_is_let_go() {
    let mut server = Server::new(Harness::new(Rows::default()).size(200, 160));
    input(&mut server, "press_down", "rows-row-0");
    input(&mut server, "drag_over", "rows-row-3");
    assert_eq!(state(&server), (1, 0));
    input(&mut server, "release", "rows-row-3");
    assert_eq!(state(&server), (0, 1));
}
