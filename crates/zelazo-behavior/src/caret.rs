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

/// The byte offset of the `index`-th char of `text`, or its length when there are fewer chars.
pub fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte)
}

/// How many chars start before byte offset `byte`; an offset inside a char or past the end counts whole chars.
pub fn byte_to_char(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|&(start, _)| start < byte).count()
}

/// The byte range of the word, the run of spaces or the punctuation around byte offset `byte`: what a double
/// click selects. At the end of the text it is the run before it.
pub fn word_range(text: &str, byte: usize) -> std::ops::Range<usize> {
    let kind = |character: char| {
        if character.is_whitespace() {
            0
        } else if character.is_alphanumeric() || character == '_' {
            1
        } else {
            2
        }
    };
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let Some(last) = chars.len().checked_sub(1) else {
        return 0..0;
    };
    let pivot = chars.partition_point(|&(start, _)| start < byte).min(last);
    let wanted = chars.get(pivot).map(|&(_, character)| kind(character));
    let same = |index: usize| chars.get(index).map(|&(_, character)| kind(character)) == wanted;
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
        assert_eq!((word(0), word(3), word(7), word(9)), ("żółw", "żółw", " ", "idzie"));
        assert_eq!((word(13), word(99)), (",", "wolno"));
        assert_eq!(word_range("", 3), 0..0);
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
