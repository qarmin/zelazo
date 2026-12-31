use crate::buffer::Buffer;

/// Where the tabs of a line put its chars: for each tab its char index and the shown column after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tabs {
    width: usize,
    stops: Vec<(usize, usize)>,
}

impl Tabs {
    /// The tabs of `text`, each reaching to the next multiple of `width` (at least 1).
    pub fn of(text: &str, width: usize) -> Self {
        Self::in_chunks([text], width)
    }

    pub fn of_line(buffer: &Buffer, line: usize, width: usize) -> Self {
        Self::in_chunks(buffer.line_chunks(line), width)
    }

    fn in_chunks<'a>(chunks: impl IntoIterator<Item = &'a str>, width: usize) -> Self {
        let width = width.max(1);
        let (mut index, mut column) = (0, 0);
        let mut stops = Vec::new();
        for chunk in chunks {
            for (nth, part) in chunk.split('\t').enumerate() {
                if nth > 0 {
                    column += width - column % width;
                    stops.push((index, column));
                    index += 1;
                }
                let chars = part.chars().count();
                index += chars;
                column += chars;
            }
        }
        Self { width, stops }
    }

    /// The columns a tab at shown column `column` takes.
    pub fn cells_at(&self, column: usize) -> usize {
        self.width - column % self.width
    }

    /// The shown column of the boundary before char `index`.
    pub fn shown(&self, index: usize) -> usize {
        let before = self.stops.partition_point(|&(tab, _)| tab < index);
        match before.checked_sub(1).and_then(|last| self.stops.get(last)) {
            Some(&(tab, after)) => after + (index - tab - 1),
            None => index,
        }
    }

    /// The char boundary nearest to a shown column; inside a tab the nearer of its two ends.
    pub fn char_at(&self, shown: usize) -> usize {
        let passed = self.stops.partition_point(|&(_, after)| after <= shown);
        let (base_char, base_shown) = passed
            .checked_sub(1)
            .and_then(|last| self.stops.get(last))
            .map_or((0, 0), |&(tab, after)| (tab + 1, after));
        let candidate = base_char + (shown - base_shown);
        match self.stops.get(passed) {
            Some(&(tab, after)) if candidate > tab => {
                let start = self.shown(tab);
                if shown - start <= after - shown { tab } else { tab + 1 }
            }
            _ => candidate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_map_chars_to_shown_columns_and_back() {
        let tabs = Tabs::of("a\tbc\t\td", 4);
        let shown: Vec<usize> = (0..=7).map(|index| tabs.shown(index)).collect();
        assert_eq!(shown, [0, 1, 4, 5, 6, 8, 12, 13]);
        let back: Vec<usize> = (0..=13).map(|column| tabs.char_at(column)).collect();
        assert_eq!(back, [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 5, 6, 6, 7]);
        assert_eq!(Tabs::of("plain", 4).shown(3), 3);
        assert_eq!(Tabs::of("plain", 4).char_at(3), 3);
    }

    #[test]
    fn the_tabs_of_a_line_in_pieces_are_those_of_its_text() {
        let text = "ąb\tcd\t\tefgh".repeat(1000);
        let buffer = Buffer::new(&format!("first\n{text}\nlast\t"));
        assert_eq!(Tabs::of_line(&buffer, 1, 4), Tabs::of(&text, 4));
        assert_eq!(Tabs::of_line(&buffer, 9, 4), Tabs::of("", 4));
    }
}
