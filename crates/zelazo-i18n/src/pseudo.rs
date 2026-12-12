/// A text as the pseudo-locale shows it: in brackets, letters accented, about a third longer. A layout that only fits
/// the original language overflows, and a text that was never translated stands out because it has no brackets.
pub fn pseudo(text: &str) -> String {
    let accented: String = text.chars().map(accent).collect();
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let padding = "~".repeat(letters.div_ceil(3));
    format!("[{accented}{padding}]")
}

fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'e' => 'é',
        'i' => 'í',
        'o' => 'ó',
        'u' => 'ú',
        'y' => 'ý',
        'c' => 'ç',
        'n' => 'ñ',
        's' => 'š',
        'z' => 'ž',
        'A' => 'Å',
        'E' => 'É',
        'I' => 'Î',
        'O' => 'Ö',
        'U' => 'Ü',
        'C' => 'Ç',
        'N' => 'Ñ',
        'S' => 'Š',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_texts_are_bracketed_accented_and_longer() {
        assert_eq!(pseudo("Save"), "[Šávé~~]");
        assert_eq!(pseudo(""), "[]");
        assert!(pseudo("Settings").chars().count() >= "Settings".len() * 13 / 10);
    }
}
