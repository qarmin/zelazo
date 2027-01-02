//! Text editing without any UI: a rope buffer with a line index, selections, an undo log made of operations and the
//! state of an IME composition. Positions are counted in `char`s, never bytes, so a position is always valid text.

mod buffer;
mod editor;
mod find;
mod found;
mod history;
mod line_edits;
mod long_lines;
mod motion;
mod replace_many;
pub mod sample;
mod selection;
mod tabs;
mod wrap;

pub use buffer::{Buffer, Edit, Position, is_line_break};
pub use editor::{Editor, Preedit};
pub use find::{MOST_FOUND, Query};
pub use history::{History, UNDO_LIMIT};
pub use motion::Motion;
pub use selection::{Selection, Selections};
pub use tabs::Tabs;
pub use wrap::{WrapGrid, Wraps, row_starts};
