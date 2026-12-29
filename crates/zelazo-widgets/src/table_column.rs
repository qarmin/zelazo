//! One column of a table.

use zelazo_ir::Justify;

/// The narrowest a column can be dragged.
pub const MIN_COLUMN_WIDTH: f32 = 32.0;

/// One column: the key names its nodes, the width is what the application keeps and a drag changes.
#[derive(Clone, Debug, PartialEq)]
pub struct TableColumn {
    pub key: String,
    pub title: String,
    /// How wide it is, or the least it is when it [grows](Self::grows).
    pub width: f32,
    /// Its part of the width the columns leave empty, against those of the others; 0 keeps it at `width`.
    pub grow: f32,
    /// Where its title and its cells stand.
    pub align: Justify,
    /// It stands still while the others scroll sideways.
    pub frozen: bool,
    /// Its cells are the titles of the rows.
    pub titles: bool,
}

impl TableColumn {
    pub fn new(key: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            width,
            grow: 0.0,
            align: Justify::Start,
            frozen: false,
            titles: false,
        }
    }

    /// Stands still at the start while the columns after it scroll sideways, as the frozen columns of a spreadsheet do;
    /// only a column that has none but such ones before it.
    #[must_use]
    pub fn frozen(mut self) -> Self {
        self.frozen = true;
        self
    }

    /// Its cells are the titles of the rows (their numbers), drawn like the header: [frozen](Self::frozen), never sorted
    /// by or moved, and in a table with [`crate::Table::selects_cells`] a press on one selects the row.
    #[must_use]
    pub fn titles_rows(mut self) -> Self {
        self.frozen = true;
        self.titles = true;
        self
    }

    /// Its title and its cells stand at the far edge, so that the digits of numbers below each other line up.
    #[must_use]
    pub fn at_end(mut self) -> Self {
        self.align = Justify::End;
        self
    }

    /// Takes `parts` of the width that the columns of the table leave empty, beside what the others that grow take: the
    /// name of a file is wide in a wide window. It ends for this column and for those before it when the user drags
    /// its edge, so that the edge stays under the pointer; those after it go on sharing what is left.
    #[must_use]
    pub fn grows(mut self, parts: f32) -> Self {
        self.grow = parts;
        self
    }

    /// In `f64`, where neither the sum of the parts nor what one of them gets runs out of numbers.
    pub(crate) fn parts(&self) -> f64 {
        if self.grow.is_finite() {
            f64::from(self.grow.max(0.0))
        } else {
            0.0
        }
    }

    /// Its width where each part of what is left is `per_part` wide, whole so that its edge is sharp.
    pub(crate) fn shown_width(&self, per_part: f64) -> f32 {
        let more = (self.parts() * per_part) as f32;
        if more > 0.0 {
            (self.width + more).floor().max(self.width)
        } else {
            self.width
        }
    }
}
