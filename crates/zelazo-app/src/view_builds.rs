//! What the view was built for: a view that is built twice for every frame costs twice and shows nothing of it.

use serde::{Deserialize, Serialize};
use zelazo_ir::NodeKey;

/// Causes named at most; the first ones between two frames tell what they are about.
const NAMED: usize = 8;

zelazo_ir::named_enum! {
    /// Why the view was built.
    #[derive(PartialOrd, Ord, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum BuildCause: "build cause" {
        /// Something the view is made of changed: the state, the theme, the window.
        State => "state",
        /// It shows the focus or a caret, and they moved.
        Focus => "focus",
        /// The pointer came to the node, left it, pressed it or moved on it, and the view asked about that
        /// (`ViewCx::is_hovered`, `is_pressed`, `pointer_over`, `pointed_part`, `carried`).
        Pointer => "pointer",
        /// The hint of the node came or went (`ViewCx::shows_hint`, `with_tooltip`).
        Hint => "hint",
        /// `Element::scroll_to` moved the node, or the framework did and the view reads its offset (`ViewCx::scroll`).
        Scroll => "scroll",
        /// The node came back to where it was with this content (`ViewCx::scroll_place`).
        ScrollPlace => "scroll_place",
        /// Rows that came above the ones in view moved the offset (`VirtualList::keep_rows_in_view`).
        KeptRows => "kept_rows",
        /// The focused field takes another kind of text than the view was told (`ViewCx::focused`).
        Field => "field",
        /// The node came out of the layout in another size than the view read (`ViewCx::size`, `viewport`, `content`).
        Size => "size",
        /// A picture of a stream has another size than the view read (`ViewCx::picture_size`).
        Picture => "picture",
        /// An `on_visible` handler sent a message.
        Visible => "visible",
        /// The view used a palette of its own for the first time (`ViewCx::themed`).
        Palette => "palette",
        /// The on-screen keyboard came to cover another part of the window (`ViewCx::keyboard_pan`).
        Keyboard => "keyboard",
    }
}

/// How often the view was built for one cause.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewBuild {
    pub cause: BuildCause,
    /// The node it was about, the first when there were several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<NodeKey>,
    pub count: u64,
}

#[derive(Debug, Default)]
pub(crate) struct ViewBuilds {
    /// What the next build is for, when it is not the state.
    next: Option<(BuildCause, Option<NodeKey>)>,
    made: Vec<ViewBuild>,
}

impl ViewBuilds {
    pub(crate) fn next_is_for(&mut self, cause: BuildCause, key: Option<NodeKey>) {
        self.next = Some((cause, key));
    }

    /// The build that was announced is not made.
    pub(crate) fn forget_next(&mut self) {
        self.next = None;
    }

    pub(crate) fn made(&mut self) {
        let (cause, key) = self.next.take().unwrap_or((BuildCause::State, None));
        if let Some(known) = self.made.iter_mut().find(|made| made.cause == cause && made.key == key) {
            known.count += 1;
        } else if self.made.len() < NAMED {
            self.made.push(ViewBuild { cause, key, count: 1 });
        }
    }

    pub(crate) fn take(&mut self) -> Vec<ViewBuild> {
        std::mem::take(&mut self.made)
    }
}
