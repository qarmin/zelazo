//! Subtrees that run right to left (`dir="rtl"`): their text takes the direction from the node, and rows built
//! through the context start at the right.

use zelazo_ir::{FlexDirection, WritingDirection};

use super::ViewCx;
use crate::Element;

impl ViewCx {
    /// Builds a subtree that runs `direction`: its root names it for the text below (`Style::direction`), and the
    /// context it builds with says it, so rows made with [`ViewCx::row_direction`] (as `zelazo_widgets::row` does)
    /// start at the right.
    pub fn directed<Msg>(
        &self,
        direction: WritingDirection,
        build: impl FnOnce(&Self) -> Element<Msg>,
    ) -> Element<Msg> {
        let inner = Self {
            direction,
            ..self.clone()
        };
        let mut element = build(&inner);
        element.node.style.effects.direction = Some(direction);
        element
    }

    /// [`ViewCx::directed`] for the view of a window, whose root may have named its own direction.
    pub(crate) fn wholly_directed<Msg>(
        &self,
        direction: WritingDirection,
        build: impl FnOnce(&Self) -> Element<Msg>,
    ) -> Element<Msg> {
        let mut own = None;
        let mut element = self.directed(direction, |cx| {
            let element = build(cx);
            own = element.node.style.effects.direction;
            element
        });
        element.node.style.effects.direction = own.or(Some(direction));
        element
    }

    pub fn direction(&self) -> WritingDirection {
        self.direction
    }

    /// The flex direction of a row here: from the left, or from the right in a right-to-left subtree.
    pub fn row_direction(&self) -> FlexDirection {
        match self.direction {
            WritingDirection::Ltr => FlexDirection::Row,
            WritingDirection::Rtl => FlexDirection::RowReverse,
        }
    }
}
