//! The same view shown twice in a window: the keys of a subtree get a name in front, in the tree and in everything
//! the view asks the context about.

use std::sync::Arc;

use zelazo_ir::{KEY_SCOPE, NodeKey};

use super::ViewCx;
use crate::Element;

impl ViewCx {
    /// Builds a subtree whose keys are its own: every key in it, and every key asked of the context `build` gets, is
    /// `scope:key` in the window, so one view can stand in two panes. Ask only that context inside; what it says of the
    /// focus ([`ViewCx::focused`]) is only about this subtree. Outside, a node goes by [`NodeKey::scoped`] (a
    /// `Task::focus`, a test, the protocol) or by what [`ViewCx::key`] put into a message. A key that already starts
    /// with the scope stays as it is.
    ///
    /// ```
    /// # use zelazo_app::{Element, ViewCx};
    /// fn pane(cx: &ViewCx) -> Element<()> {
    ///     Element::container("pane").child(Element::text("path", "/home"))
    /// }
    /// # let cx = &ViewCx::default();
    /// let panes = Element::container("panes")
    ///     .child(cx.scoped("left", pane))
    ///     .child(cx.scoped("right", pane));
    /// assert_eq!(panes.node().children[1].children[0].key.as_str(), "right:path");
    /// ```
    pub fn scoped<Msg>(&self, scope: &str, build: impl FnOnce(&Self) -> Element<Msg>) -> Element<Msg> {
        let outer = self.scope.as_deref().unwrap_or_default();
        let scope: Arc<str> = format!("{outer}{scope}{KEY_SCOPE}").into();
        let inner = Self {
            scope: Some(Arc::clone(&scope)),
            ..self.clone()
        };
        let mut element = build(&inner);
        element.enter_scope(&scope);
        element
    }

    /// The key a node built here as `key` has in the window: `key` itself outside of [`ViewCx::scoped`].
    pub fn key(&self, key: &str) -> NodeKey {
        match &self.scope {
            Some(scope) if !key.starts_with(&**scope) => NodeKey::joined(scope, key),
            _ => NodeKey::new(key),
        }
    }

    /// What stands before the keys built here.
    pub(crate) fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }

    /// Whether the node the window knows as `node` is the one built here as `key`.
    pub(super) fn is_key_of(&self, node: &NodeKey, key: &str) -> bool {
        match &self.scope {
            None => node.as_str() == key,
            Some(_) => *node == self.key(key),
        }
    }

    /// What a node of the window is called here; `None` for one outside of the subtree being built.
    pub(super) fn name_here<'a>(&self, node: &'a NodeKey) -> Option<&'a str> {
        match &self.scope {
            None => Some(node.as_str()),
            Some(scope) => node.as_str().strip_prefix(&**scope),
        }
    }
}
