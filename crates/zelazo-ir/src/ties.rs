//! How a node takes part in the keyboard focus, and the nodes it belongs with.

use serde::{Deserialize, Serialize};

use crate::NodeKey;

/// The nodes a node names. In one box, since few nodes name any and a node is kept small.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ties {
    /// A click here focuses that node instead, as Slint's `forward-focus`: the rows of a list hand the keyboard to it. Around
    /// that node, this one is the box of it: its border lights up under the pointer and it shows the focus ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_focus: Option<NodeKey>,
    /// This node was opened by that one and stands elsewhere in the tree (a menu of a field, drawn by the root): a press in
    /// it is no press outside of what holds the owner, so the popover the field is in stays open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<NodeKey>,
    /// What is in this node goes sideways with that scrolling one (the header of a table with its rows): the keyboard focus
    /// coming to a node in it scrolls that one sideways to show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrolls_with: Option<NodeKey>,
}

/// What a node that a press or a key can reach does with the keyboard focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Focusing {
    /// Tab stops at it and a press focuses it.
    #[default]
    Whole,
    /// A press focuses it, and Tab passes it by: a button in every row of a list, which the keys of the list reach
    /// another way (`tabindex="-1"` of a web page).
    ByPress,
    /// A press leaves the focus where it is, and Tab passes the node by: a key of an on-screen keyboard, which types into
    /// the field that has the focus.
    Kept,
    /// As `Whole`, and a letter typed where nothing takes it goes into this text field with the focus: the search of a
    /// page.
    ByTyping,
    /// As `Whole`, and Enter in a one-line field beside it that does not want Enter itself presses this button: the default
    /// button of a dialog or of a form.
    ByEnter,
}
