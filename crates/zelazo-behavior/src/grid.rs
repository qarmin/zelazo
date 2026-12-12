use crate::ListSelection;

/// Which cell of a grid of equal cells (a wall of thumbnails) is selected, with the arrow keys of a file manager's icon
/// view: left and right step by cell, up and down by row, and down from a row onto a shorter last row lands on its
/// last cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridSelection {
    list: ListSelection,
    columns: usize,
}

impl GridSelection {
    pub fn new(len: usize, columns: usize, selected: Option<usize>) -> Self {
        Self {
            list: ListSelection::new(len, selected),
            columns: columns.max(1),
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.list.selected()
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    /// The window was resized and fits another number of cells in a row.
    pub fn set_columns(&mut self, columns: usize) {
        self.columns = columns.max(1);
    }

    pub fn set_len(&mut self, len: usize) {
        self.list.set_len(len);
    }

    pub fn select(&mut self, index: usize) -> bool {
        self.list.select(index)
    }

    pub fn left(&mut self) -> bool {
        self.list.previous(false)
    }

    pub fn right(&mut self) -> bool {
        self.list.next(false)
    }

    pub fn up(&mut self) -> bool {
        match self.selected() {
            None => self.list.last(),
            Some(index) if index >= self.columns => self.list.select(index - self.columns),
            Some(_) => false,
        }
    }

    pub fn down(&mut self) -> bool {
        let last = self.list.len().saturating_sub(1);
        match self.selected() {
            None => self.list.first(),
            Some(index) if index / self.columns < last / self.columns => {
                self.list.select((index + self.columns).min(last))
            }
            Some(_) => false,
        }
    }

    /// Page Up and Page Down: `rows` rows at a time, clamped to the first and last cell.
    pub fn page_up(&mut self, rows: usize) -> bool {
        self.list.page_up(rows.max(1) * self.columns)
    }

    pub fn page_down(&mut self, rows: usize) -> bool {
        self.list.page_down(rows.max(1) * self.columns)
    }

    pub fn first(&mut self) -> bool {
        self.list.first()
    }

    pub fn last(&mut self) -> bool {
        self.list.last()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_move_by_a_row_and_stop_at_the_ends() {
        let mut grid = GridSelection::new(10, 4, Some(1));
        assert!(grid.down() && grid.selected() == Some(5));
        assert!(
            grid.down() && grid.selected() == Some(9),
            "a shorter last row ends on its last cell"
        );
        assert!(!grid.down());
        assert!(grid.up() && grid.selected() == Some(5));
        assert!(grid.up() && grid.selected() == Some(1));
        assert!(!grid.up());
    }

    #[test]
    fn left_and_right_step_by_a_cell_across_rows() {
        let mut grid = GridSelection::new(6, 3, Some(2));
        assert!(grid.right() && grid.selected() == Some(3));
        assert!(grid.left() && grid.left() && grid.selected() == Some(1));
        assert!(grid.first() && !grid.left());
    }

    #[test]
    fn nothing_selected_starts_at_an_end_and_paging_moves_whole_rows() {
        let mut grid = GridSelection::new(20, 5, None);
        assert!(grid.down() && grid.selected() == Some(0));
        assert!(grid.page_down(2) && grid.selected() == Some(10));
        assert!(grid.page_down(9) && grid.selected() == Some(19));
        assert!(grid.page_up(1) && grid.selected() == Some(14));
        let mut up = GridSelection::new(20, 5, None);
        assert!(up.up() && up.selected() == Some(19));
        grid.set_columns(0);
        assert_eq!(grid.columns(), 1);
    }
}
