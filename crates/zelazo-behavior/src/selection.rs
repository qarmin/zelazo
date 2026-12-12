/// Which row of a list is selected, with the keyboard moves of a list box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListSelection {
    len: usize,
    selected: Option<usize>,
}

impl ListSelection {
    pub fn new(len: usize, selected: Option<usize>) -> Self {
        Self {
            len,
            selected: selected.filter(|&index| index < len),
        }
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The list changed length: a selection that no longer exists moves to the last row, or is dropped for an empty list.
    pub fn set_len(&mut self, len: usize) {
        self.len = len;
        self.selected = self
            .selected
            .and_then(|index| len.checked_sub(1).map(|last| index.min(last)));
    }

    pub fn select(&mut self, index: usize) -> bool {
        if index >= self.len || self.selected == Some(index) {
            return false;
        }
        self.selected = Some(index);
        true
    }

    /// Down arrow; nothing selected starts at the first row. At the end it stays, or wraps when asked to.
    pub fn next(&mut self, wrap: bool) -> bool {
        let target = match self.selected {
            None => 0,
            Some(index) if index + 1 < self.len => index + 1,
            Some(_) if wrap => 0,
            Some(index) => index,
        };
        self.select(target)
    }

    /// Up arrow; nothing selected starts at the last row.
    pub fn previous(&mut self, wrap: bool) -> bool {
        let last = self.len.saturating_sub(1);
        let target = match self.selected {
            None => last,
            Some(index) if index > 0 => index - 1,
            Some(_) if wrap => last,
            Some(index) => index,
        };
        self.select(target)
    }

    pub fn first(&mut self) -> bool {
        self.select(0)
    }

    pub fn last(&mut self) -> bool {
        self.len.checked_sub(1).is_some_and(|last| self.select(last))
    }

    pub fn page_down(&mut self, rows: usize) -> bool {
        let target = self.selected.map_or(0, |index| index.saturating_add(rows.max(1)));
        self.len
            .checked_sub(1)
            .is_some_and(|last| self.select(target.min(last)))
    }

    pub fn page_up(&mut self, rows: usize) -> bool {
        let target = self.selected.map_or(0, |index| index.saturating_sub(rows.max(1)));
        self.select(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_start_at_the_ends_and_stop_or_wrap_there() {
        let mut list = ListSelection::new(3, None);
        assert!(list.next(false) && list.selected() == Some(0));
        assert!(
            list.next(false) && list.next(false) && !list.next(false),
            "stays on the last row"
        );
        assert_eq!(list.selected(), Some(2));
        assert!(list.next(true));
        assert_eq!(list.selected(), Some(0), "wrapped around");
        let mut up = ListSelection::new(3, None);
        assert!(up.previous(false));
        assert_eq!(up.selected(), Some(2), "up from nothing starts at the bottom");
        assert!(up.previous(false) && up.previous(false) && !up.previous(false));
        assert!(up.previous(true));
        assert_eq!(up.selected(), Some(2));
    }

    #[test]
    fn selecting_reports_whether_anything_changed() {
        let mut list = ListSelection::new(4, Some(1));
        assert!(!list.select(1) && !list.select(9));
        assert!(list.select(3) && !list.last() && list.first());
        assert_eq!(list.selected(), Some(0));
    }

    #[test]
    fn paging_moves_by_a_page_and_clamps() {
        let mut list = ListSelection::new(25, Some(3));
        assert!(list.page_down(10) && list.selected() == Some(13));
        assert!(list.page_down(100) && list.selected() == Some(24));
        assert!(list.page_up(10) && list.page_up(10) && list.page_up(10));
        assert_eq!(list.selected(), Some(0));
    }

    #[test]
    fn a_shorter_list_clamps_the_selection_and_an_empty_one_drops_it() {
        let mut list = ListSelection::new(10, Some(8));
        list.set_len(5);
        assert_eq!(list.selected(), Some(4));
        list.set_len(0);
        assert_eq!(list.selected(), None);
        assert!(list.is_empty() && !list.next(true) && !list.last() && !list.page_down(3));
        assert_eq!(
            ListSelection::new(3, Some(7)).selected(),
            None,
            "an out of range start is ignored"
        );
    }
}
