use serde::{
    Deserialize, Serialize,
    de::{Deserializer, SeqAccess, Visitor},
    ser::{SerializeSeq, Serializer},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EventKind {
    Press,
    DoublePress,
    ContextMenu,
    Change,
    Submit,
    Focus,
    Blur,
    Scroll,
    Drag,
    /// A key pressed while the node has focus; a node that handles it owns its own text editing.
    Key,
    /// Text typed (or composed by an input method) while the node has focus.
    Text,
    /// The pointer button went down on the node; carries where, unlike `Press`, which is the finished click.
    PointerDown,
    /// The pointer button went down anywhere outside the node and its children: what closes a popup.
    PressOutside,
    /// The button that went down on the node was released after a drag: where, so a dragged thing can land there.
    Drop,
    /// The button stays down on the node: after half a second, then again and again while it is held, and once
    /// more when it is let go.
    Hold,
    /// The button that went down on the node went up, wherever the pointer is, or the press was lost (the pointer
    /// left the window, the finger began to scroll): what ends a momentary action such as a jog button.
    PointerUp,
    /// The node's value (`Pan::Value`) was moved by a drag or by the glide after it, and whether it came to rest.
    Slide,
    /// A key pressed in the window, whatever has focus, offered to the node before the focused one hears it.
    Shortcut,
    /// A key let go: heard only by the node that got its press.
    KeyUp,
    /// The pointer came onto the node or something inside it, or left them all.
    Hover,
    /// Files dragged from another application over the node, dropped on it, or taken away again.
    Files,
    /// Two fingers spread or pinched over the node, a touchpad pinch, or the wheel turned with Ctrl held: a zoom by a
    /// factor around a point.
    Pinch,
    /// The rows a virtual list shows changed (scrolled or resized): the first and one past the last visible row.
    Visible,
    /// The node came into view, or went out of it again.
    InView,
    /// The middle button went down on the node or inside it, with the position.
    MiddlePress,
    /// The back or forward side button of a mouse went down on the node or inside it, with the position.
    NavPress,
    /// The touch menu of a text field is asked for without a hold: a finger tapped the caret of the focused field
    /// where it already stood, or tapped twice and took a word.
    TextMenu,
    /// Not an event but a switch next to `Pinch`: the plain wheel zooms the node's pinch listener and the wheel with
    /// Ctrl scrolls it, the other way round than by default. Needs no handler.
    WheelZoom,
    /// Not an event but a switch next to `Drag`: a drag from the node held near the edge of the box that scrolls it
    /// scrolls that box. Needs no handler.
    DragScroll,
    /// The node's number set outright, by an assistive technology or a script and not by the pointer or a key.
    SetValue,
    /// Not an event but a switch: a drag from the node carries it over the window, to the nodes that listen for `DragOver`.
    /// Needs no handler.
    Carry,
    /// A node that carries is dragged over this one, let go on it, or taken away again.
    DragOver,
    /// The pointer moved over the node or something inside it with no button down.
    PointerMove,
    /// The wheel turned over the node or something inside it, before what scrolls around it.
    Wheel,
    /// Not an event but a switch: a press of the secondary button on the node lasts, as one of the main button does, and
    /// tells `PointerDown`, `Drag`, `Drop` and `PointerUp`. Needs no handler.
    PressedBySecondary,
    /// As `PressedBySecondary`, for the middle button.
    PressedByMiddle,
    /// A drag of the node ended without a release: Escape, a finger the system or a second finger took away.
    DragCancel,
    /// The pointer button went down on the node or anything inside it, before the press does anything else.
    PressInside,
    /// A node that carries has been over this one for a while: what is closed opens.
    DragRest,
    /// The node is opened or closed, whichever it is not now, by an assistive technology or a script and not by the
    /// pointer or a key.
    Expand,
}

impl EventKind {
    const ALL: [Self; 40] = [
        Self::Press,
        Self::DoublePress,
        Self::ContextMenu,
        Self::Change,
        Self::Submit,
        Self::Focus,
        Self::Blur,
        Self::Scroll,
        Self::Drag,
        Self::Key,
        Self::Text,
        Self::PointerDown,
        Self::PressOutside,
        Self::Drop,
        Self::Hold,
        Self::PointerUp,
        Self::Slide,
        Self::Shortcut,
        Self::KeyUp,
        Self::Hover,
        Self::Files,
        Self::Pinch,
        Self::Visible,
        Self::InView,
        Self::MiddlePress,
        Self::NavPress,
        Self::TextMenu,
        Self::WheelZoom,
        Self::DragScroll,
        Self::SetValue,
        Self::Carry,
        Self::DragOver,
        Self::PointerMove,
        Self::Wheel,
        Self::PressedBySecondary,
        Self::PressedByMiddle,
        Self::DragCancel,
        Self::PressInside,
        Self::DragRest,
        Self::Expand,
    ];

    /// Changes how another event of the node comes about, and is never sent itself.
    pub const fn is_switch(self) -> bool {
        matches!(
            self,
            Self::WheelZoom | Self::DragScroll | Self::Carry | Self::PressedBySecondary | Self::PressedByMiddle
        )
    }

    const fn bit(self) -> u64 {
        1 << self as u32
    }
}

/// The events a node listens for, in the order of `EventKind`; serialized as a list. Kept in the five bytes the
/// kinds need, since a word would make every `Node` larger than eight cache lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EventKinds([u8; KIND_BYTES]);

const KIND_BYTES: usize = 5;
const _: () = assert!(EventKind::ALL.len() <= 8 * KIND_BYTES);

impl EventKinds {
    pub const fn is_empty(self) -> bool {
        self.bits() == 0
    }

    /// One bit per kind, in the order of `EventKind`.
    pub(crate) const fn bits(self) -> u64 {
        let [a, b, c, d, e] = self.0;
        u64::from_le_bytes([a, b, c, d, e, 0, 0, 0])
    }

    const fn of_bits(bits: u64) -> Self {
        let [a, b, c, d, e, ..] = bits.to_le_bytes();
        Self([a, b, c, d, e])
    }

    /// Whether the node itself answers the pointer or the focus: it listens for anything but shortcuts, which are
    /// heard wherever the pointer and the focus are, key releases, which follow a press it got another way, files
    /// dropped on it, which come from another application, what is dragged over it from another node, pinches, which take
    /// two fingers, the wheel, a pointer that only moves over it, other buttons than the main one, a drag that is taken back, a number set from outside, being opened from outside, where it is scrolled, and what it shows or whether it shows.
    pub const fn interactive(self) -> bool {
        self.bits()
            & !(EventKind::Shortcut.bit()
                | EventKind::KeyUp.bit()
                | EventKind::Files.bit()
                | EventKind::DragOver.bit()
                | EventKind::DragRest.bit()
                | EventKind::Pinch.bit()
                | EventKind::WheelZoom.bit()
                | EventKind::DragScroll.bit()
                | EventKind::Scroll.bit()
                | EventKind::Visible.bit()
                | EventKind::InView.bit()
                | EventKind::SetValue.bit()
                | EventKind::Expand.bit()
                | EventKind::PointerMove.bit()
                | EventKind::Wheel.bit()
                | EventKind::PressedBySecondary.bit()
                | EventKind::PressedByMiddle.bit()
                | EventKind::DragCancel.bit())
            != 0
    }

    /// Whether the node is a place for the keyboard focus by what it hears: as `interactive`, without what only follows
    /// the pointer over all that is in the node, or around it (a row that shows its buttons under the pointer, a popup
    /// that a press beside it closes, a window that a press raises).
    pub const fn takes_focus(self) -> bool {
        let followed = EventKind::Hover.bit()
            | EventKind::PressOutside.bit()
            | EventKind::PressInside.bit()
            | EventKind::MiddlePress.bit()
            | EventKind::NavPress.bit();
        Self::of_bits(self.bits() & !followed).interactive()
    }

    /// Whether keys are all it takes the focus for.
    pub const fn hears_only_keys(self) -> bool {
        self.contains(EventKind::Key) && !Self::of_bits(self.bits() & !EventKind::Key.bit()).takes_focus()
    }

    /// Whether the pointer over the node lights it (the `-hover` and `-pressed` colors): only a node that a click or a
    /// value change answers does. A background that merely takes a drag, a pointer-down, a drop or a hover (a window's
    /// title bar, a canvas, a panel) stays as it is, and so does a list the pointer merely crosses.
    pub const fn highlights(self) -> bool {
        // A node that takes the keys and the pointer is a control (a slider), not a background.
        let control =
            self.contains(EventKind::Key) && (self.contains(EventKind::Drag) || self.contains(EventKind::PointerDown));
        control
            || self.bits()
                & (EventKind::Press.bit()
                    | EventKind::Change.bit()
                    | EventKind::Submit.bit()
                    | EventKind::Hold.bit()
                    | EventKind::PointerUp.bit()
                    | EventKind::Slide.bit())
                != 0
    }

    pub const fn contains(self, kind: EventKind) -> bool {
        self.bits() & kind.bit() != 0
    }

    /// Whether the kind was new.
    pub const fn insert(&mut self, kind: EventKind) -> bool {
        let new = !self.contains(kind);
        *self = Self::of_bits(self.bits() | kind.bit());
        new
    }

    pub const fn len(self) -> usize {
        self.bits().count_ones() as usize
    }

    pub fn iter(self) -> impl Iterator<Item = EventKind> {
        EventKind::ALL.into_iter().filter(move |&kind| self.contains(kind))
    }
}

impl FromIterator<EventKind> for EventKinds {
    fn from_iter<I: IntoIterator<Item = EventKind>>(kinds: I) -> Self {
        let mut set = Self::default();
        for kind in kinds {
            set.insert(kind);
        }
        set
    }
}

impl Serialize for EventKinds {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for kind in self.iter() {
            seq.serialize_element(&kind)?;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for EventKinds {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Kinds;

        impl<'de> Visitor<'de> for Kinds {
            type Value = EventKinds;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a list of event kinds")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<EventKinds, A::Error> {
                let mut set = EventKinds::default();
                while let Some(kind) = seq.next_element::<EventKind>()? {
                    set.insert(kind);
                }
                Ok(set)
            }
        }

        deserializer.deserialize_seq(Kinds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_its_own_bit_and_the_list_keeps_the_order() {
        for (index, kind) in EventKind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, index);
        }
        let kinds: EventKinds = [EventKind::Drop, EventKind::Press, EventKind::Press]
            .into_iter()
            .collect();
        let json = serde_json::to_string(&kinds).unwrap();
        assert_eq!(json, r#"["press","drop"]"#);
        assert_eq!(serde_json::from_str::<EventKinds>(&json).unwrap(), kinds);
    }

    #[test]
    fn a_popup_listening_for_keys_and_outside_presses_does_not_light_under_the_pointer() {
        let popup: EventKinds = [EventKind::PressOutside, EventKind::Key].into_iter().collect();
        assert!(!popup.highlights());
        let item: EventKinds = [EventKind::Press].into_iter().collect();
        assert!(item.highlights());
    }
}

#[cfg(test)]
mod highlight_tests {
    use super::{EventKind, EventKinds};

    #[test]
    fn only_a_click_or_a_change_lights_a_node() {
        let kinds = |list: &[EventKind]| list.iter().copied().collect::<EventKinds>();
        assert!(kinds(&[EventKind::Press]).highlights());
        assert!(kinds(&[EventKind::PointerDown, EventKind::Drag, EventKind::Key]).highlights());
        assert!(kinds(&[EventKind::Change, EventKind::Drag]).highlights());
        for background in [
            EventKind::Drag,
            EventKind::PointerDown,
            EventKind::Drop,
            EventKind::Hover,
            EventKind::Scroll,
        ] {
            assert!(!kinds(&[background]).highlights(), "{background:?}");
        }
    }
}
