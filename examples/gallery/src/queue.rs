//! Rows that glide to their new places when others come, go or change their order, and stay where they are when the list
//! is scrolled and the others come above them.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{NodeKey, Role};
use zelazo_widgets::{button, group_box, label, row, row_wrap, virtual_list};

use crate::{Msg, marks_page::MarkMsg};

const HEIGHT: f32 = 162.0;
const ROW_HEIGHT: f32 = 32.0;
const FIRST: u32 = 6;
const MOST: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueMsg {
    /// A new one before all others.
    Add,
    /// The first one goes.
    Serve,
    Reverse,
}

#[derive(Clone, Debug)]
pub struct Queue {
    pub waiting: Vec<u32>,
    next: u32,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            waiting: (1..=FIRST).collect(),
            next: FIRST + 1,
        }
    }
}

impl Queue {
    pub(crate) fn update(&mut self, msg: QueueMsg) {
        match msg {
            QueueMsg::Add => {
                self.waiting.insert(0, self.next);
                self.waiting.truncate(MOST);
                self.next += 1;
            }
            QueueMsg::Serve => {
                self.waiting.drain(..self.waiting.len().min(1));
            }
            QueueMsg::Reverse => self.waiting.reverse(),
        }
    }

    pub(crate) fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let ticket = |index: usize| self.waiting.get(index).copied().unwrap_or_default();
        let list = virtual_list(cx, "queue", "Queue", self.waiting.len(), cx.line_box(ROW_HEIGHT))
            .height(HEIGHT)
            .keep_rows_in_view()
            .build_keyed(ticket, |index| {
                let ticket = ticket(index);
                let text = label(&format!("ticket-{ticket}"), format!("Ticket {ticket}"));
                row(
                    cx,
                    NodeKey::formatted(format_args!("queue-item-{ticket}")).as_str(),
                    Space::Sm,
                    [text],
                )
                .role(Role::ListItem)
                .map_node(|mut node| {
                    node.layout.grow = 1.0;
                    node.layout.padding.left = cx.space(Space::Sm);
                    node.layout.padding.right = cx.space(Space::Sm);
                    node
                })
            });
        let nobody = self.waiting.is_empty();
        let act = |key: &str, text: &str, msg: QueueMsg| {
            button(cx, key, text)
                .secondary()
                .disabled(nobody && msg != QueueMsg::Add)
                .on_press(Msg::Mark(MarkMsg::Queue(msg)))
        };
        let buttons = row_wrap(
            cx,
            "queue-buttons",
            Space::Sm,
            [
                act("queue-add", "Add on top", QueueMsg::Add),
                act("queue-serve", "Take the first", QueueMsg::Serve),
                act("queue-reverse", "Turn round", QueueMsg::Reverse),
            ],
        );
        group_box(cx, "queue-box", "Rows that glide", [buttons, list])
    }
}
