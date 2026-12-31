//! Blocks of cells as the text spreadsheets put on the clipboard and take from it.

/// The cells of `rows`, each a line of cells set apart by tabs. A cell with a tab, a line break or a quote at its
/// start is put in quotes, as spreadsheets do. A last row of one empty cell ends with a line break, or nobody could tell
/// it is there.
pub fn cells_to_text<Row>(rows: impl IntoIterator<Item = Row>) -> String
where
    Row: IntoIterator<Item: AsRef<str>>,
{
    let mut text = String::new();
    for (at, row) in rows.into_iter().enumerate() {
        if at > 0 {
            text.push('\n');
        }
        for (at, cell) in row.into_iter().enumerate() {
            if at > 0 {
                text.push('\t');
            }
            let cell = cell.as_ref();
            if cell.contains(['\t', '\n', '\r']) || cell.starts_with('"') {
                text.push('"');
                text.push_str(&cell.replace('"', "\"\""));
                text.push('"');
            } else {
                text.push_str(cell);
            }
        }
    }
    if text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// The rows of cells in a text from the clipboard: tabs and line breaks set them apart, except in a cell that begins
/// with a quote. The line break spreadsheets put after the last row begins no row.
pub fn cells_from_text(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![String::new()]];
    let mut letters = text.chars().peekable();
    let (mut quoted, mut at_start) = (false, true);
    while let Some(letter) = letters.next() {
        let starts = std::mem::take(&mut at_start);
        let ends_cell = !quoted && matches!(letter, '\t' | '\n' | '\r');
        if ends_cell {
            at_start = true;
            if letter == '\t' {
                if let Some(row) = rows.last_mut() {
                    row.push(String::new());
                }
                continue;
            }
            if letter == '\r' {
                letters.next_if_eq(&'\n');
            }
            if letters.peek().is_some() {
                rows.push(vec![String::new()]);
            }
        } else if letter == '"' && starts {
            quoted = true;
        } else if letter == '"' && quoted && letters.next_if_eq(&'"').is_none() {
            quoted = false;
        } else if let Some(cell) = rows.last_mut().and_then(|row| row.last_mut()) {
            cell.push(letter);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_with_tabs_breaks_and_quotes_come_back() {
        let cells = [["a", "two\nlines", ""], ["\"q\" x", "a \"b\"", "tab\there"]];
        let text = cells_to_text(cells);
        assert_eq!(text, "a\t\"two\nlines\"\t\n\"\"\"q\"\" x\"\ta \"b\"\t\"tab\there\"");
        assert_eq!(cells_from_text(&text), cells);
    }

    #[test]
    fn an_empty_cell_under_others_comes_back() {
        for cells in [
            vec![["a"], [""]],
            vec![[""], [""]],
            vec![["a\n"], [""], [""]],
            vec![[""]],
        ] {
            assert_eq!(cells_from_text(&cells_to_text(&cells)), cells);
        }
    }

    #[test]
    fn a_text_of_another_program_is_read() {
        assert_eq!(cells_from_text("1\t2\r\n3\t4\r\n"), [["1", "2"], ["3", "4"]]);
        assert_eq!(cells_from_text("one"), [["one"]]);
        assert_eq!(cells_from_text(""), [[""]]);
        assert_eq!(cells_from_text("a\n\nb"), [["a"], [""], ["b"]]);
        assert_eq!(cells_from_text("\"never ends\t"), [["never ends\t"]]);
    }
}
