/// The index of the caret offset nearest to `x` (see `TextEngine::caret_offsets`); 0 when there are none. Offsets
/// grow from left to right in left-to-right text and fall in right-to-left runs, so none is assumed sorted. On a tie
/// the lower index wins.
pub fn nearest_boundary(offsets: &[f32], x: f32) -> usize {
    let mut best = (0, f32::INFINITY);
    for (index, &offset) in offsets.iter().enumerate() {
        let distance = (offset - x).abs();
        if distance < best.1 {
            best = (index, distance);
        }
    }
    best.0
}

/// The width of the line these caret offsets are of: the largest, which is the last one in a text from the left.
pub fn line_width(offsets: &[f32]) -> f32 {
    offsets.iter().copied().fold(0.0, f32::max)
}

/// The byte offset of the `index`-th char of `text`, or its length when there are fewer chars.
pub fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte)
}

/// Whether `byte` goes on a char of UTF-8 that began before it.
fn is_continuation(byte: u8) -> bool {
    byte & 0b1100_0000 == 0b1000_0000
}

/// How many chars start before byte offset `byte`; an offset inside a char or past the end counts whole chars.
pub fn byte_to_char(text: &str, byte: usize) -> usize {
    let before = text.as_bytes().get(..byte).unwrap_or(text.as_bytes());
    // Counted in bytes a block at a time, which the compiler turns into SIMD.
    (before.chunks(u8::MAX.into()))
        .map(|block| usize::from((block.iter()).map(|&byte| u8::from(!is_continuation(byte))).sum::<u8>()))
        .sum()
}

/// The byte range of the word, the run of spaces or the punctuation around byte offset `byte`: what a double
/// click selects. Where two of them meet it is the word, else the punctuation: a press on the right half of a word's last
/// char is nearest to the offset behind it. It stays on its line, so an empty line has none.
pub fn word_range(text: &str, byte: usize) -> std::ops::Range<usize> {
    const BREAKS: [char; 2] = ['\n', '\r'];
    let byte = byte.min(text.len());
    let (before, after) = (text.get(..byte), text.get(byte..));
    let start = before.and_then(|before| before.rfind(BREAKS)).map_or(0, |at| at + 1);
    let end = after
        .and_then(|after| after.find(BREAKS))
        .map_or(text.len(), |at| byte + at);
    let word = word_on_line(text.get(start..end).unwrap_or_default(), byte - start);
    start + word.start..start + word.end
}

fn word_on_line(text: &str, byte: usize) -> std::ops::Range<usize> {
    let kind = |character: char| {
        if character.is_whitespace() {
            0
        } else if character.is_alphanumeric() || character == '_' {
            2
        } else {
            1
        }
    };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let Some(last) = chars.len().checked_sub(1) else {
        return 0..0;
    };
    let at = chars.partition_point(|&(start, _)| start < byte).min(last);
    let kind_at = |index: usize| chars.get(index).map(|&(_, character)| kind(character));
    let pivot = at
        .checked_sub(1)
        .filter(|&before| kind_at(before) > kind_at(at))
        .unwrap_or(at);
    let wanted = kind_at(pivot);
    let same = |index: usize| kind_at(index) == wanted;
    let mut start = pivot;
    while start > 0 && same(start - 1) {
        start -= 1;
    }
    let mut end = pivot + 1;
    while end <= last && same(end) {
        end += 1;
    }
    let byte_of = |index: usize| chars.get(index).map_or(text.len(), |&(at, _)| at);
    byte_of(start)..byte_of(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_boundary_wins_and_the_ends_clamp() {
        let offsets = [0.0, 10.0, 30.0];
        let at = |x: f32| nearest_boundary(&offsets, x);
        assert_eq!(
            (at(-5.0), at(4.0), at(5.0), at(6.0), at(21.0), at(99.0)),
            (0, 0, 0, 1, 2, 2)
        );
        assert_eq!(nearest_boundary(&[], 5.0), 0);
        assert_eq!(nearest_boundary(&[0.0], 5.0), 0);
    }

    #[test]
    fn the_nearest_boundary_of_right_to_left_offsets_counts_from_the_right() {
        let offsets = [30.0, 20.0, 10.0, 0.0];
        let at = |x: f32| nearest_boundary(&offsets, x);
        assert_eq!((at(99.0), at(21.0), at(14.0), at(-3.0)), (0, 1, 2, 3));
        let mixed = [0.0, 10.0, 30.0, 20.0, 40.0];
        assert_eq!((nearest_boundary(&mixed, 29.0), nearest_boundary(&mixed, 21.0)), (2, 3));
    }

    #[test]
    fn a_word_range_is_the_run_of_one_kind_around_the_offset() {
        let text = "żółw idzie, wolno";
        let word = |byte: usize| text.get(word_range(text, byte)).unwrap_or_default();
        assert_eq!(
            (word(0), word(3), word(9), word(99)),
            ("żółw", "żółw", "idzie", "wolno")
        );
        assert_eq!((word(7), word(8)), ("żółw", "idzie"), "at both ends of a word");
        assert_eq!(
            (word(13), word(14)),
            ("idzie", ","),
            "a word before a sign, that before a space"
        );
        assert_eq!(word_range("a   b", 2), 1..4);
        assert_eq!(word_range("", 3), 0..0);
    }

    #[test]
    fn a_word_range_stays_on_its_line() {
        let text = "one  \n\n  two\r\n\n";
        let around = |byte: usize| word_range(text, byte);
        assert_eq!(around(4), 3..5, "spaces at the end of a line");
        assert_eq!(around(5), 3..5, "the end of that line");
        assert_eq!(around(6), 6..6, "an empty line");
        assert_eq!(around(7), 7..9, "spaces at the start of a line");
        assert_eq!(around(12), 9..12, "before the end of a line of Windows");
        assert_eq!(around(14), 14..14, "the empty line under it");
        assert_eq!(around(text.len()), 15..15, "the empty last line");
    }

    #[test]
    fn char_and_byte_offsets_convert_both_ways_and_clamp() {
        let text = "aąb";
        assert_eq!(
            (char_to_byte(text, 0), char_to_byte(text, 2), char_to_byte(text, 9)),
            (0, 3, 4)
        );
        assert_eq!(
            (
                byte_to_char(text, 0),
                byte_to_char(text, 3),
                byte_to_char(text, 2),
                byte_to_char(text, 99)
            ),
            (0, 2, 2, 3)
        );
    }
}
