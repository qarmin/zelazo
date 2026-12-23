//! A feed that asks for its next entries before the reader comes to its end.

use std::time::Duration;

use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, NodeKey, Role};
use zelazo_widgets::{column, group_box, label, muted, skeleton};

use crate::{Msg, marks_page::MarkMsg};

const PAGE: usize = 8;
const ALL: usize = 40;
const HEIGHT: f32 = 160.0;
/// How long the made-up server takes.
const ANSWER: Duration = Duration::from_millis(600);
/// How far below the edge the end is when the next entries are asked for: about two of them.
const AHEAD: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedMsg {
    /// The end comes near.
    EndNear,
    Arrived,
}

#[derive(Clone, Copy, Debug)]
pub struct Feed {
    pub entries: usize,
}

impl Default for Feed {
    fn default() -> Self {
        Self { entries: PAGE }
    }
}

impl Feed {
    pub(crate) fn update(&mut self, msg: FeedMsg) -> Task<Msg> {
        match msg {
            FeedMsg::EndNear => return Task::after(ANSWER, Msg::Mark(MarkMsg::Feed(FeedMsg::Arrived))),
            FeedMsg::Arrived => self.entries = (self.entries + PAGE).min(ALL),
        }
        Task::none()
    }

    pub(crate) fn view(self, cx: &ViewCx) -> Element<Msg> {
        let entries = (1..=self.entries).map(|entry| label(&format!("entry-{entry}"), format!("Entry {entry}")));
        let end = if self.entries < ALL {
            // Named after the entries before it, so that every page has an end of its own to hear of.
            Element::container(NodeKey::formatted(format_args!("feed-end-{}", self.entries)))
                .named("Loading")
                .child(skeleton("feed-next", Dimension::Px(120.0), 16.0))
                .on_in_view(AHEAD, |near| near.then_some(Msg::Mark(MarkMsg::Feed(FeedMsg::EndNear))))
        } else {
            muted("feed-all", "That is all.")
        };
        let feed = column(cx, "feed", Space::Sm, entries.chain([end]))
            .role(Role::ScrollView)
            .named("Entries")
            .map_node(|mut node| {
                node.layout.size.height = Dimension::Px(HEIGHT);
                node.layout.overflow_y = zelazo_ir::Overflow::Scroll;
                node
            });
        group_box(cx, "feed-box", "Entries that load on the way", [feed])
    }
}
