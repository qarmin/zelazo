use zelazo_ir::tokens::{short_name, space};

use crate::Theme;

/// How large the stock controls are, from the theme's optional `space.control_*`, `space.mark`, `space.switch_*`,
/// `space.table_*` and `space.tree_*` tokens; a theme without one keeps the desktop size of
/// [`ControlSizes::default`]. For a user's larger text (`Theme::text_scale`) what holds a line is taller by what the
/// line grew, the marks as much larger as the text. A touch theme raises them to 48 px targets, a compact one lowers them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlSizes {
    /// The least height of a button, a field, a tab, a dropdown and a list row; a spin box step button is as wide.
    pub height: f32,
    /// The room above and below the text of those controls.
    pub padding_y: f32,
    /// The side of a checkbox box and a radio circle.
    pub mark: f32,
    pub switch_width: f32,
    pub switch_height: f32,
    pub switch_thumb: f32,
    pub table_row: f32,
    pub table_header: f32,
    pub tree_row: f32,
    /// How far each level of a tree is moved right.
    pub tree_indent: f32,
}

impl Default for ControlSizes {
    fn default() -> Self {
        Self {
            height: 32.0,
            padding_y: 6.0,
            mark: 18.0,
            switch_width: 36.0,
            switch_height: 20.0,
            switch_thumb: 14.0,
            table_row: 26.0,
            table_header: 30.0,
            tree_row: 24.0,
            tree_indent: 16.0,
        }
    }
}

impl ControlSizes {
    pub fn of(theme: &Theme) -> Self {
        let stock = Self::default();
        let size = |token: &str, fallback: f32| theme.space.get(short_name(token)).copied().unwrap_or(fallback);
        let growth = theme.line_growth();
        let holds_a_line = |token: &str, fallback: f32| size(token, fallback) + growth;
        let mark = |token: &str, fallback: f32| theme.beside_text(size(token, fallback));
        Self {
            height: holds_a_line(space::CONTROL_HEIGHT, stock.height),
            padding_y: size(space::CONTROL_PADDING_Y, stock.padding_y),
            mark: mark(space::MARK, stock.mark),
            switch_width: mark(space::SWITCH_WIDTH, stock.switch_width),
            switch_height: mark(space::SWITCH_HEIGHT, stock.switch_height),
            switch_thumb: mark(space::SWITCH_THUMB, stock.switch_thumb),
            table_row: holds_a_line(space::TABLE_ROW, stock.table_row),
            table_header: holds_a_line(space::TABLE_HEADER, stock.table_header),
            tree_row: holds_a_line(space::TREE_ROW, stock.tree_row),
            tree_indent: mark(space::TREE_INDENT, stock.tree_indent),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TextScale;

    fn sizes(scale: f32) -> ControlSizes {
        ControlSizes::of(&Theme::dark().with_text_scale(TextScale::new(scale).unwrap()))
    }

    #[test]
    fn controls_grow_with_a_larger_text_and_stay_beside_a_smaller_one() {
        let stock = ControlSizes::of(&Theme::dark());
        assert_eq!((sizes(1.0), sizes(0.8)), (stock, stock));
        let line = Theme::dark().typography["body"].line_height;
        let doubled = sizes(2.0);
        assert_eq!(doubled.height, stock.height + line);
        assert_eq!(doubled.table_row, stock.table_row + line);
        assert_eq!(
            (doubled.mark, doubled.switch_width),
            (stock.mark * 2.0, stock.switch_width * 2.0)
        );
        assert_eq!(doubled.padding_y, stock.padding_y);
    }
}
