//! The last messages by name, whoever keeps the whole log or not: what a frame that nobody expected was drawn for.

use std::{
    collections::VecDeque,
    fmt::{self, Debug, Write},
};

use crate::log::Source;

/// Messages remembered; a burst of more within one frame names only its last ones.
const KEPT: usize = 64;
const LONGEST_NAME: usize = 60;

/// A message that may have changed the view: not one whose update returned `Task::keep_view`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentMessage {
    /// Which update it was, counted as `Runtime::updates` does.
    pub update: u64,
    /// Its variant without what it carries: `Save`, `Editor.Typed`.
    pub name: String,
    pub source: Source,
}

#[derive(Debug, Default)]
pub(crate) struct RecentMessages(VecDeque<RecentMessage>);

impl RecentMessages {
    pub(crate) fn push(&mut self, message: RecentMessage) {
        if self.0.len() == KEPT {
            self.0.pop_front();
        }
        self.0.push_back(message);
    }

    pub(crate) fn after(&self, update: u64) -> Vec<RecentMessage> {
        let newer = self.0.iter().rev().take_while(|message| message.update > update);
        let mut messages: Vec<_> = newer.cloned().collect();
        messages.reverse();
        messages
    }
}

/// The name of a message from its `Debug`: the variants it is nested in up to the first value, joined by dots. What a
/// message carries (a typed text, a listing) is neither shown nor formatted further than that.
pub(crate) fn message_name(msg: &impl Debug) -> String {
    let mut name = Name::default();
    // The error only stops the formatting at the first value.
    write!(name, "{msg:?}").unwrap_or_default();
    name.text
}

#[derive(Default)]
struct Name {
    text: String,
    /// An opening bracket came last: a variant may follow, a value ends the name.
    opened: bool,
}

impl Write for Name {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for letter in text.chars() {
            let fits = self.text.len() < LONGEST_NAME;
            match letter {
                '(' if !self.opened && !self.text.is_empty() => self.opened = true,
                'A'..='Z' if self.opened && fits => {
                    self.opened = false;
                    self.text.push('.');
                    self.text.push(letter);
                }
                // `{:#?}` breaks the line after a bracket.
                '\n' | ' ' if self.opened => {}
                'a'..='z' | 'A'..='Z' if !self.opened && fits => self.text.push(letter),
                '0'..='9' | '_' if !self.opened && !self.text.is_empty() && fits => self.text.push(letter),
                _ => return Err(fmt::Error),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    #[expect(dead_code, reason = "read only by `Debug`")]
    enum Msg {
        Tick,
        Row2(usize),
        Editor(Inner),
        Resized { width: u32 },
        Loaded(Result<Vec<u8>, String>),
        Move(Option<(i32, i32)>),
    }

    #[derive(Debug)]
    #[expect(dead_code, reason = "read only by `Debug`")]
    enum Inner {
        Typed(String),
    }

    #[test]
    fn a_message_is_named_by_its_variants_and_not_by_what_it_carries() {
        let name = |msg: Msg| message_name(&msg);
        assert_eq!(name(Msg::Tick), "Tick");
        assert_eq!(name(Msg::Row2(3)), "Row2");
        assert_eq!(name(Msg::Editor(Inner::Typed("Secret".to_owned()))), "Editor.Typed");
        assert_eq!(name(Msg::Resized { width: 3 }), "Resized");
        assert_eq!(name(Msg::Loaded(Ok(vec![1; 1000]))), "Loaded.Ok");
        assert_eq!(name(Msg::Move(Some((-1, 2)))), "Move.Some");
        assert_eq!(message_name(&7), "", "a message that is a bare value has no name");
    }

    #[test]
    fn the_messages_after_an_update_come_in_order_and_only_the_last_are_kept() {
        let mut recent = RecentMessages::default();
        for update in 1..=KEPT as u64 + 2 {
            recent.push(RecentMessage {
                update,
                name: "Tick".to_owned(),
                source: Source::Timer,
            });
        }
        let last = KEPT as u64 + 2;
        let numbers = |after| recent.after(after).iter().map(|m| m.update).collect::<Vec<_>>();
        assert_eq!(numbers(last - 2), [last - 1, last]);
        assert_eq!(numbers(last), Vec::<u64>::new());
        assert_eq!(numbers(0).len(), KEPT);
    }
}
