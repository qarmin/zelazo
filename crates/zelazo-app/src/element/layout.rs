//! One-call changes of a node's layout, so a view does not build a whole `LayoutStyle` to grow a node or fix a size.

use zelazo_ir::{Align, Dimension, Edges, Size, TextOverflow};

use super::Element;

impl<Msg> Element<Msg> {
    /// Takes the room left in the parent's main direction (`flex-grow: 1`).
    #[must_use]
    pub fn grow(mut self) -> Self {
        self.node.layout.grow = 1.0;
        self
    }

    /// Takes the room the others leave in the parent's main direction and no more, whatever is in it: what does not fit
    /// scrolls, wraps or is cut in here instead of pushing its neighbours out of the window. [`Self::grow`] alone keeps a
    /// box at least as large as its content.
    #[must_use]
    pub fn takes_rest(mut self) -> Self {
        let layout = &mut self.node.layout;
        layout.grow = 1.0;
        layout.basis = Dimension::Px(0.0);
        layout.min_size = Size {
            width: Dimension::Px(0.0),
            height: Dimension::Px(0.0),
        };
        self
    }

    /// A fixed width in pixels.
    #[must_use]
    pub fn width(mut self, px: f32) -> Self {
        self.node.layout.size.width = Dimension::Px(px);
        self
    }

    /// No wider than this, however long its text is.
    #[must_use]
    pub fn max_width(mut self, px: f32) -> Self {
        self.node.layout.max_size.width = Dimension::Px(px);
        self
    }

    /// A fixed height in pixels.
    #[must_use]
    pub fn height(mut self, px: f32) -> Self {
        self.node.layout.size.height = Dimension::Px(px);
        self
    }

    /// The whole width and height of the parent.
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.node.layout.size.width = Dimension::Percent(100.0);
        self.node.layout.size.height = Dimension::Percent(100.0);
        self
    }

    /// The same room inside the node on every side.
    #[must_use]
    pub fn padding(mut self, px: f32) -> Self {
        self.node.layout.padding = Edges::all(px);
        self
    }

    /// Room inside the node: `vertical` above and below, `horizontal` left and right.
    #[must_use]
    pub fn padding_xy(mut self, horizontal: f32, vertical: f32) -> Self {
        self.node.layout.padding = Edges::symmetric(vertical, horizontal);
        self
    }

    /// The same room outside the node on every side.
    #[must_use]
    pub fn margin(mut self, px: f32) -> Self {
        self.node.layout.margin = Edges::all(px);
        self
    }

    /// The space between the node's children.
    #[must_use]
    pub fn gap(mut self, px: f32) -> Self {
        self.node.layout.gap = px;
        self
    }

    /// Where the node stands across its parent's main direction, whatever the parent aligns its children to.
    #[must_use]
    pub fn align_self(mut self, align: Align) -> Self {
        self.node.layout.align_self = Some(align);
        self
    }

    /// Text that does not fit ends in an ellipsis on one line: the node may shrink below its text's width, which a
    /// flex row would not allow otherwise. `style` and `layout` called after it take it back, as they replace everything.
    #[must_use]
    pub fn ellipsis(mut self) -> Self {
        self.node.style = std::mem::take(&mut self.node.style).text_overflow(TextOverflow::Ellipsis);
        self.node.layout.min_size.width = Dimension::Px(0.0);
        self
    }

    /// Like [`Self::ellipsis`], but the line keeps its start and its end and loses its middle (a file name keeps its
    /// extension).
    #[must_use]
    pub fn ellipsis_middle(mut self) -> Self {
        self.node.style = std::mem::take(&mut self.node.style).text_overflow(TextOverflow::EllipsisMiddle);
        self.node.layout.min_size.width = Dimension::Px(0.0);
        self
    }
}

#[cfg(test)]
mod tests {
    use zelazo_ir::TextOverflow;

    use super::*;

    #[test]
    fn shorthands_change_one_field_each_and_keep_the_rest() {
        let built = Element::<()>::text("name", "report.pdf")
            .grow()
            .width(120.0)
            .padding(4.0)
            .ellipsis()
            .build();
        let layout = &built.node.layout;
        assert_eq!(layout.grow, 1.0);
        assert_eq!(layout.size.width, Dimension::Px(120.0));
        assert_eq!(layout.size.height, Dimension::Auto);
        assert_eq!(layout.padding, Edges::all(4.0));
        assert_eq!(layout.min_size.width, Dimension::Px(0.0));
        assert_eq!(
            built.node.style.effects.text.as_ref().map(|text| text.overflow),
            Some(TextOverflow::Ellipsis)
        );
    }

    #[test]
    fn fill_takes_the_whole_parent() {
        let built = Element::<()>::container("box").fill().build();
        assert_eq!(built.node.layout.size.width, Dimension::Percent(100.0));
        assert_eq!(built.node.layout.size.height, Dimension::Percent(100.0));
    }
}
