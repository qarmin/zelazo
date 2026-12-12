use zelazo_ir::tokens::{short_name, space};

use crate::Theme;

/// How large the stock controls are, from the theme's optional `space.control_*`, `space.mark`, `space.switch_*`,
/// `space.table_*` and `space.tree_*` tokens; a theme without one keeps the desktop size of
/// [`ControlSizes::default`]. A touch theme raises them to 48 px targets, a compact one lowers them.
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
        Self {
            height: size(space::CONTROL_HEIGHT, stock.height),
            padding_y: size(space::CONTROL_PADDING_Y, stock.padding_y),
            mark: size(space::MARK, stock.mark),
            switch_width: size(space::SWITCH_WIDTH, stock.switch_width),
            switch_height: size(space::SWITCH_HEIGHT, stock.switch_height),
            switch_thumb: size(space::SWITCH_THUMB, stock.switch_thumb),
            table_row: size(space::TABLE_ROW, stock.table_row),
            table_header: size(space::TABLE_HEADER, stock.table_header),
            tree_row: size(space::TREE_ROW, stock.tree_row),
            tree_indent: size(space::TREE_INDENT, stock.tree_indent),
        }
    }
}
