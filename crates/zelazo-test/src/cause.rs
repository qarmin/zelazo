//! Why a frame was drawn: what marked the screen as out of date since the frame before, the messages the application
//! took meanwhile and the nodes on their way. An idle window that draws frames says here what keeps it busy.

use std::fmt;

use serde::{Deserialize, Serialize};
use zelazo_app::{RecentMessage, RenamedNode, Source};
use zelazo_ir::NodeKey;

use crate::{harness::HarnessCore, tree::DamageKind};

/// Messages and moving nodes named at most; the first ones of a frame tell what it is about.
const NAMED: usize = 8;

zelazo_ir::named_enum! {
    /// What marked the frame as out of date.
    #[derive(PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Reason: "reason" {
        /// The first frame, another size or scale, or the application was told something of its window.
        Window => "window",
        /// The system asked for the picture again, the last frame was lost, or the debug overlay changed.
        System => "system",
        /// A theme, a font, a system preference, a node changed from outside.
        Settings => "settings",
        Pointer => "pointer",
        Keyboard => "keyboard",
        /// A box was scrolled, by whatever moved it.
        Scroll => "scroll",
        /// The application took a message (`FrameCauses::messages`).
        Message => "message",
        /// The view was built again without a message: a delayed tooltip came due, or a window drew after another.
        View => "view",
        /// A color, a place or an angle on its way, or a spinner (`FrameCauses::moving`).
        Transition => "transition",
        /// What a finger flung goes on, pages come to rest, a drag at the edge of a list scrolls it.
        Glide => "glide",
        /// A box pulled past its end springs back.
        Spring => "spring",
        Caret => "caret",
        /// A new picture of a video, or a picture that arrived.
        Media => "media",
        /// A test or a control client moved the clock.
        Clock => "clock",
    }
}

/// A message among the causes of a frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageCause {
    /// The variant without what it carries: `Save`, `Editor.Typed`.
    pub name: String,
    pub source: Source,
    pub count: usize,
}

/// Why a frame was drawn: every cause since the frame before that changed the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameCauses {
    pub reasons: Vec<Reason>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<MessageCause>,
    /// The nodes that were on their way (`Reason::Transition`, `Glide`, `Spring`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moving: Vec<NodeKey>,
}

impl FrameCauses {
    pub fn add_reason(&mut self, reason: Reason) {
        if let Err(place) = self.reasons.binary_search(&reason) {
            self.reasons.insert(place, reason);
        }
    }

    fn add_message(&mut self, name: String, source: Source, count: usize) {
        let same = |known: &&mut MessageCause| known.name == name && known.source == source;
        if let Some(known) = self.messages.iter_mut().find(same) {
            known.count += count;
        } else if self.messages.len() < NAMED {
            self.messages.push(MessageCause { name, source, count });
        }
    }

    fn add_moving(&mut self, keys: Vec<NodeKey>) {
        for key in keys {
            if self.moving.len() < NAMED && !self.moving.contains(&key) {
                self.moving.push(key);
            }
        }
    }

    fn add(&mut self, other: Self) {
        for reason in other.reasons {
            self.add_reason(reason);
        }
        for message in other.messages {
            self.add_message(message.name, message.source, message.count);
        }
        self.add_moving(other.moving);
    }

    /// `labels` without the nodes: over a whole session what moved is told by its kind, or a list that fades in row by
    /// row would push everything else out.
    pub(crate) fn kinds(&self) -> Vec<String> {
        let messages = self.messages.iter().map(MessageCause::label);
        let named = !self.messages.is_empty();
        let reasons = self
            .reasons
            .iter()
            .filter(|reason| !(named && **reason == Reason::Message));
        let mut kinds: Vec<String> = reasons.map(ToString::to_string).chain(messages).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    /// One short text per cause, to count them over many frames: `pointer`, `message Tick (timer)`, `transition save`.
    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = Vec::new();
        for reason in &self.reasons {
            match reason {
                Reason::Message if !self.messages.is_empty() => {
                    labels.extend(self.messages.iter().map(MessageCause::label));
                }
                Reason::Transition | Reason::Glide | Reason::Spring if !self.moving.is_empty() => {
                    labels.extend(self.moving.iter().map(|key| format!("{reason} {key}")));
                }
                _ => labels.push(reason.to_string()),
            }
        }
        labels.sort_unstable();
        labels.dedup();
        labels
    }
}

impl fmt::Display for FrameCauses {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.labels().join(", "))
    }
}

impl MessageCause {
    fn label(&self) -> String {
        let source = match &self.source {
            Source::Event { .. } => "event",
            Source::Task => "task",
            Source::Direct => "direct",
            Source::Timer => "timer",
            Source::Inbox => "inbox",
        };
        match self.name.as_str() {
            "" => format!("message ({source})"),
            name => format!("message {name} ({source})"),
        }
    }
}

/// The reasons a frame is owed for; none when the screen is up to date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owed(u32);

impl Owed {
    pub(crate) const fn new(reason: Reason) -> Self {
        Self(1 << reason as u32)
    }

    pub(crate) const fn add(&mut self, reason: Reason) {
        self.0 |= Self::new(reason).0;
    }

    pub(crate) const fn add_if(&mut self, wanted: bool, reason: Reason) {
        if wanted {
            self.add(reason);
        }
    }

    pub(crate) const fn any(self) -> bool {
        self.0 != 0
    }

    fn reasons(self) -> impl Iterator<Item = Reason> {
        let all = Reason::ALL.iter().copied();
        all.filter(move |reason| self.0 & Self::new(*reason).0 != 0)
    }
}

/// What a window keeps to tell why it drew.
#[derive(Debug, Default)]
pub(crate) struct Causes {
    /// What slid since the last frame.
    slid: Vec<NodeKey>,
    /// The last update whose message a frame was already drawn for.
    update: u64,
    last: FrameCauses,
    unshown: FrameCauses,
}

impl Causes {
    /// A new picture of a video goes to the screen without a new frame.
    pub(crate) fn unshown_new_picture(&mut self) {
        self.unshown.add_reason(Reason::Media);
    }
}

impl HarnessCore {
    /// The nodes that lost what the framework keeps for them because their keys changed (`DesignLint::ChangingKey`).
    pub fn renamed_nodes(&self) -> Vec<RenamedNode> {
        self.runtime.renamed_nodes()
    }

    /// Why the last frame was drawn.
    pub fn frame_causes(&self) -> &FrameCauses {
        &self.causes.last
    }

    /// Why the window has something to show: the causes of every frame since this was last called that changed the
    /// picture or started something that moves.
    pub fn take_frame_causes(&mut self) -> FrameCauses {
        std::mem::take(&mut self.causes.unshown)
    }

    pub(crate) fn note_slide(&mut self, key: &NodeKey) {
        self.dirty.add(Reason::Glide);
        self.causes.slid.push(key.clone());
    }

    /// What asks for a frame now; read before it is made, which forgets most of it.
    pub(crate) fn causes_now(&mut self) -> FrameCauses {
        let now = self.runtime.clock().now_ms();
        let mut causes = FrameCauses::default();
        for reason in self.dirty.reasons() {
            causes.add_reason(reason);
        }
        causes.add_moving(std::mem::take(&mut self.causes.slid));
        match &self.rendered {
            Some(rendered) if self.animation.1.is_some_and(|due| due <= now) => {
                causes.add_reason(Reason::Transition);
                causes.add_moving(self.animation.0.moving(&rendered.list));
            }
            Some(_) => {}
            None => causes.add_reason(Reason::Window),
        }
        if self.next_overshoot_ms().is_some_and(|due| due <= now) {
            causes.add_reason(Reason::Spring);
            causes.add_moving(self.overshoot.iter().map(|overshoot| overshoot.key().clone()).collect());
        }
        causes
    }

    /// The frame is made: its causes with the messages taken since the one before.
    pub(crate) fn note_causes(&mut self, mut causes: FrameCauses) {
        for RecentMessage { name, source, .. } in self.runtime.messages_after(self.causes.update) {
            causes.add_reason(Reason::Message);
            causes.add_message(name, source, 1);
        }
        self.causes.update = self.runtime.updates();
        let changed = self.unshown.0 != DamageKind::None;
        if changed || self.next_animation_ms().is_some() {
            self.causes.unshown.add(causes.clone());
        }
        self.causes.last = causes;
    }
}
