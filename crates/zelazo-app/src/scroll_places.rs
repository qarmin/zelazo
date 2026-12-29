//! Where a scrolling node was in each of the contents it shows in turn (`ViewCx::scroll_place`): the folders of a file
//! manager, the files of an editor, the conversations of a chat.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{PoisonError, atomic::Ordering},
};

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;

use crate::{HeldRows, ScrollOffset, StartAxis, UiStore, ViewCx};

/// How many places of contents that do not show are kept, of all nodes together: the oldest goes first.
const PLACES_KEPT: usize = 1000;
/// Of how many of them the heights of all rows are kept too, for a list that measures its rows; the others are guessed
/// again and go on with the row that was in view.
const HEIGHTS_KEPT: usize = 20;

/// A place the content was too short for so far: a listing that comes in parts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Wait {
    goal: ScrollOffset,
    /// Where the node stands meanwhile; anywhere else, somebody scrolled it and the wait is over.
    at: ScrollOffset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Shown {
    name: String,
    wait: Option<Wait>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Place {
    At(ScrollOffset),
    /// At the end of a node kept there (`ViewCx::keep_at_end`), wherever that is by now.
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Left {
    key: NodeKey,
    name: String,
    place: Place,
    /// What a list that measures its rows knew of them.
    #[serde(skip)]
    rows: Option<HeldRows>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScrollPlaces {
    shown: BTreeMap<NodeKey, Shown>,
    /// The one left last is at the end.
    left: VecDeque<Left>,
}

impl ScrollPlaces {
    fn take_left(&mut self, key: &NodeKey, name: &str) -> Option<Left> {
        let index = self
            .left
            .iter()
            .position(|left| left.key == *key && left.name == name)?;
        self.left.remove(index)
    }

    fn leave(&mut self, left: Left) {
        self.left.push_back(left);
        let old = self.left.len().checked_sub(HEIGHTS_KEPT + 1);
        if let Some(rows) = old.and_then(|old| self.left.get_mut(old)?.rows.as_mut()) {
            rows.forget_tops();
        }
        if self.left.len() > PLACES_KEPT {
            self.left.pop_front();
        }
    }
}

impl UiStore {
    /// What a node shows by the name its view gave it (`ViewCx::scroll_place`).
    pub fn scroll_place(&self, key: &NodeKey) -> Option<&str> {
        self.places.shown.get(key).map(|shown| shown.name.as_str())
    }

    /// Notes where the contents that stopped showing were, and sends every node that shows another one to its place;
    /// whether a node was sent.
    pub(crate) fn scroll_places_asked(
        &mut self,
        mut asked: BTreeMap<NodeKey, String>,
        rows: &mut BTreeMap<NodeKey, crate::held_rows::Ask>,
    ) -> bool {
        let stays = |(key, shown): (&NodeKey, &mut Shown)| asked.get(key) == Some(&shown.name);
        let gone: Vec<(NodeKey, Shown)> = self
            .places
            .shown
            .extract_if(.., |key, shown| !stays((key, shown)))
            .collect();
        for (key, shown) in gone {
            let place = self.place_of(&key, shown.wait);
            let rows = self.measured_rows(&key);
            self.places.leave(Left {
                key,
                name: shown.name,
                place,
                rows,
            });
        }
        asked.retain(|key, _| !self.places.shown.contains_key(key));
        let sent = !asked.is_empty();
        for (key, name) in asked {
            let left = self.places.take_left(&key, &name);
            let place = left.as_ref().map(|left| left.place);
            // What was held for the last content says nothing about this one.
            self.ends.remove(&key);
            self.far_starts.forget(&key);
            if let Some((held, by)) = rows.get_mut(&key) {
                *by = 0.0;
                if held.knows_tops() {
                    *held = left.and_then(|left| left.rows).unwrap_or_default();
                }
            }
            let wait = if let Some(Place::At(goal)) = place {
                self.scroll.insert(key.clone(), goal);
                self.far_starts.sent_to(&key, StartAxis::Across);
                self.far_starts.sent_to(&key, StartAxis::Down);
                Some(Wait { goal, at: goal })
            } else {
                self.scroll.remove(&key);
                None
            };
            self.places.shown.insert(key, Shown { name, wait });
        }
        sent
    }

    fn place_of(&self, key: &NodeKey, wait: Option<Wait>) -> Place {
        let offset = self.scroll.get(key).copied().unwrap_or_default();
        match wait {
            Some(wait) if wait.at == offset => Place::At(wait.goal),
            _ if self.is_at_end(key) => Place::End,
            _ => Place::At(offset),
        }
    }

    /// The nodes that have a place to come back to in a content they do not show now.
    pub(crate) fn nodes_with_places(&self) -> impl Iterator<Item = &NodeKey> {
        self.places.left.iter().map(|left| &left.key)
    }

    /// The nodes that wait for their content to be long enough for their place.
    pub fn waiting_places(&self) -> impl Iterator<Item = &NodeKey> {
        let shown = self.places.shown.iter();
        shown.filter(|(_, shown)| shown.wait.is_some()).map(|(key, _)| key)
    }

    /// Where the waiting nodes go in a layout that lets them scroll as far as `ranges` say.
    pub fn place_steps(&self, ranges: &[(NodeKey, ScrollOffset)]) -> Vec<(NodeKey, ScrollOffset)> {
        let step = |(key, range): &(NodeKey, ScrollOffset)| {
            let wait = self.places.shown.get(key)?.wait?;
            let offset = self.scroll.get(key).copied().unwrap_or_default();
            let to = wait.goal.within(*range);
            (wait.at == offset && to != offset).then(|| (key.clone(), to))
        };
        ranges.iter().filter_map(step).collect()
    }

    /// Takes the steps of `place_steps`; a node that reached its place, or that somebody scrolled, waits no longer.
    pub fn settle_places(&mut self, ranges: &[(NodeKey, ScrollOffset)]) {
        for (key, to) in self.place_steps(ranges) {
            if let Some(wait) = self.places.shown.get_mut(&key).and_then(|shown| shown.wait.as_mut()) {
                wait.at = to;
            }
            self.scroll.insert(key, to);
        }
        for (key, _) in ranges {
            let offset = self.scroll.get(key).copied().unwrap_or_default();
            if let Some(shown) = self.places.shown.get_mut(key) {
                shown.wait = shown.wait.filter(|wait| wait.at == offset && wait.goal != offset);
            }
        }
    }
}

impl ViewCx {
    /// Says what the scrolling node with this key shows, so that each content keeps the place it was scrolled to:
    /// a folder come back to, or a list built again after another page, is where the user left it, and one not seen yet
    /// starts at its beginning (at its end with [`ViewCx::keep_at_end`]). Ask in every build. The place of a content that
    /// is too short for it (a listing that comes in parts) waits until there is enough of it or the user scrolls. A new
    /// request of `Element::scroll_to` goes before the place.
    ///
    /// ```
    /// # use zelazo_app::{App, Element, Task, ViewCx};
    /// # use zelazo_ir::{LayoutStyle, Overflow};
    /// # struct Files { folder: String, names: Vec<String> }
    /// # impl App for Files {
    /// # type Msg = ();
    /// # fn update(&mut self, _: ()) -> Task<()> { Task::none() }
    /// fn view(&self, cx: &ViewCx) -> Element<()> {
    ///     cx.scroll_place("files", self.folder.as_str());
    ///     Element::container("files")
    ///         .layout(LayoutStyle { overflow_y: Overflow::Scroll, ..LayoutStyle::default() })
    ///         .with_children(self.names.iter().map(|name| Element::text(format!("file-{name}"), name.as_str())))
    /// }
    /// # }
    /// ```
    pub fn scroll_place(&self, key: &str, name: impl Into<String>) {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let mut asked = self.places_asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(self.key(key), name.into());
    }

    pub(crate) fn take_places_asked(&self) -> BTreeMap<NodeKey, String> {
        std::mem::take(&mut *self.places_asked.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "list";

    fn down(y: f64) -> ScrollOffset {
        ScrollOffset { x: 0.0, y }
    }

    fn show(ui: &mut UiStore, name: &str) -> bool {
        ui.scroll_places_asked(
            BTreeMap::from([(NodeKey::new(LIST), name.to_owned())]),
            &mut BTreeMap::new(),
        )
    }

    fn lay(ui: &mut UiStore, range: f64) -> f64 {
        ui.settle_places(&[(NodeKey::new(LIST), down(range))]);
        ui.scroll.get(&NodeKey::new(LIST)).map_or(0.0, |offset| offset.y)
    }

    #[test]
    fn each_name_has_its_place_also_after_the_node_was_gone() {
        let key = NodeKey::new(LIST);
        let mut ui = UiStore::default();
        assert!(show(&mut ui, "a"));
        ui.scroll_by(&key, 0.0, 300.0);
        assert!(!show(&mut ui, "a"), "the same content stays where it is");
        assert!(show(&mut ui, "b"));
        assert_eq!(lay(&mut ui, 900.0).to_bits(), 0.0_f64.to_bits());
        ui.scroll_by(&key, 0.0, 40.0);
        assert!(!ui.scroll_places_asked(BTreeMap::new(), &mut BTreeMap::new()));
        ui.scroll.clear();
        show(&mut ui, "a");
        assert_eq!(lay(&mut ui, 900.0).to_bits(), 300.0_f64.to_bits());
        show(&mut ui, "b");
        assert_eq!(lay(&mut ui, 900.0).to_bits(), 40.0_f64.to_bits());
        assert_eq!(ui.waiting_places().count(), 0);
    }

    #[test]
    fn a_place_waits_for_its_content_until_somebody_scrolls() {
        let key = NodeKey::new(LIST);
        let mut ui = UiStore::default();
        show(&mut ui, "a");
        ui.scroll_by(&key, 0.0, 300.0);
        for scrolls in [false, true] {
            show(&mut ui, "b");
            show(&mut ui, "a");
            assert_eq!(lay(&mut ui, 0.0).to_bits(), 0.0_f64.to_bits());
            show(&mut ui, "b");
            show(&mut ui, "a");
            assert_eq!(
                lay(&mut ui, 100.0).to_bits(),
                100.0_f64.to_bits(),
                "left while it waited"
            );
            if scrolls {
                ui.scroll_by(&key, 0.0, -10.0);
            }
            let there = if scrolls { 90.0_f64 } else { 300.0 };
            assert_eq!(lay(&mut ui, 900.0).to_bits(), there.to_bits());
            assert_eq!(ui.waiting_places().count(), 0);
        }
    }

    #[test]
    fn the_oldest_places_are_forgotten_and_the_rest_survives_a_reload() {
        let mut ui = UiStore::default();
        for index in 0..PLACES_KEPT + 10 {
            show(&mut ui, &index.to_string());
        }
        assert_eq!(ui.places.left.len(), PLACES_KEPT);
        let read = UiStore::from_json(&ui.to_json().unwrap()).unwrap();
        assert_eq!(read.places, ui.places);
    }
}
