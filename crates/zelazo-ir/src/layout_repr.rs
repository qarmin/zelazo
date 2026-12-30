use std::ops::{Deref, DerefMut};

use serde::{Deserialize, Serialize};

use crate::{
    Align, Dimension, Display, Edges, FlexDirection, GridPlace, Justify, LayoutStyle, Overflow, Position, Size, Track,
    layout::{is_default, is_one, one},
};

/// Tracks of a grid (`display: grid`, rows beyond `rows` take the sizes of `auto_rows` in turn) and where a node goes
/// when its parent is a grid.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    pub auto_rows: Vec<Track>,
    pub column: GridPlace,
    pub row: GridPlace,
    /// Not of a grid, but as rare: [`LayoutStyle::scrolled_height`].
    pub scrolled_height: Option<f64>,
}

static NO_GRID: Grid = Grid {
    columns: Vec::new(),
    rows: Vec::new(),
    auto_rows: Vec::new(),
    column: GridPlace { start: None, span: 0 },
    row: GridPlace { start: None, span: 0 },
    scrolled_height: None,
};

/// A `Grid` allocated only once something writes to it; an empty slot reads as the default grid.
#[derive(Clone, Debug, Default)]
pub struct GridSlot(Option<Box<Grid>>);

impl Deref for GridSlot {
    type Target = Grid;

    fn deref(&self) -> &Grid {
        self.0.as_deref().unwrap_or(&NO_GRID)
    }
}

impl DerefMut for GridSlot {
    fn deref_mut(&mut self) -> &mut Grid {
        self.0.get_or_insert_default()
    }
}

impl PartialEq for GridSlot {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl From<Grid> for GridSlot {
    fn from(grid: Grid) -> Self {
        Self((grid != NO_GRID).then(|| Box::new(grid)))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct LayoutStyleRepr {
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) display: Display,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) direction: FlexDirection,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) wrap: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) gap: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) padding: Edges<f32>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) margin: Edges<f32>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) size: Size<Dimension>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) min_size: Size<Dimension>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) max_size: Size<Dimension>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) grow: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub(crate) shrink: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) basis: Dimension,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) align_items: Align,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) align_self: Option<Align>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) justify: Justify,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) position: Position,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) inset: Edges<Option<f32>>,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) overflow_x: Overflow,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) overflow_y: Overflow,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) aspect_ratio: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) scrolled_height: Option<f64>,
    /// Tracks of a grid (`display: grid`); rows beyond `rows` take the sizes of `auto_rows` in turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) columns: Vec<Track>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) rows: Vec<Track>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) auto_rows: Vec<Track>,
    /// Where this node goes when its parent is a grid.
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) grid_column: GridPlace,
    #[serde(skip_serializing_if = "is_default")]
    pub(crate) grid_row: GridPlace,
}

impl From<LayoutStyleRepr> for LayoutStyle {
    fn from(repr: LayoutStyleRepr) -> Self {
        Self {
            display: repr.display,
            direction: repr.direction,
            wrap: repr.wrap,
            gap: repr.gap,
            padding: repr.padding,
            margin: repr.margin,
            size: repr.size,
            min_size: repr.min_size,
            max_size: repr.max_size,
            grow: repr.grow,
            shrink: repr.shrink,
            basis: repr.basis,
            align_items: repr.align_items,
            align_self: repr.align_self,
            justify: repr.justify,
            position: repr.position,
            inset: repr.inset,
            overflow_x: repr.overflow_x,
            overflow_y: repr.overflow_y,
            aspect_ratio: repr.aspect_ratio,
            grid: Grid {
                columns: repr.columns,
                rows: repr.rows,
                auto_rows: repr.auto_rows,
                column: repr.grid_column,
                row: repr.grid_row,
                scrolled_height: repr.scrolled_height,
            }
            .into(),
        }
    }
}

impl From<LayoutStyle> for LayoutStyleRepr {
    fn from(style: LayoutStyle) -> Self {
        let grid = style.grid.0.map_or_default(|grid| *grid);
        Self {
            display: style.display,
            direction: style.direction,
            wrap: style.wrap,
            gap: style.gap,
            padding: style.padding,
            margin: style.margin,
            size: style.size,
            min_size: style.min_size,
            max_size: style.max_size,
            grow: style.grow,
            shrink: style.shrink,
            basis: style.basis,
            align_items: style.align_items,
            align_self: style.align_self,
            justify: style.justify,
            position: style.position,
            inset: style.inset,
            overflow_x: style.overflow_x,
            overflow_y: style.overflow_y,
            aspect_ratio: style.aspect_ratio,
            scrolled_height: grid.scrolled_height,
            columns: grid.columns,
            rows: grid.rows,
            auto_rows: grid.auto_rows,
            grid_column: grid.column,
            grid_row: grid.row,
        }
    }
}

impl Default for LayoutStyleRepr {
    fn default() -> Self {
        LayoutStyle::default().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_written_back_to_its_default_is_still_the_default_style() {
        let mut style = LayoutStyle::default();
        style.grid.columns.push(Track::Auto);
        assert!(!style.is_default());
        style.grid.columns.clear();
        assert!(style.is_default());
        assert_eq!(serde_json::to_string(&style).unwrap(), "{}");
    }

    #[test]
    fn grid_fields_keep_their_names_and_place_in_json() {
        let mut style = LayoutStyle {
            gap: 2.0,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        };
        style.grid.rows = vec![Track::Fr(1.0)];
        style.grid.row = GridPlace::at(2);
        let json = serde_json::to_string(&style).unwrap();
        assert_eq!(
            json,
            r#"{"gap":2.0,"overflow_y":"clip","rows":[{"fr":1.0}],"grid_row":{"start":2,"span":1}}"#
        );
        assert_eq!(serde_json::from_str::<LayoutStyle>(&json).unwrap(), style);
    }
}
