use icu_decimal::{DecimalFormatter, input::Decimal};

use super::Locale;

/// The digits after the last mark between thousands, also where the groups before them have two (India).
const LAST_GROUP: usize = 3;
/// More digits after the point than an `f64` holds are none of its own.
const MAX_DECIMALS: usize = 17;

pub(super) struct Numbers {
    formatter: DecimalFormatter,
    digits: [char; 10],
    /// Before the decimals.
    mark: char,
    /// Between the thousands.
    group: Option<char>,
}

impl Numbers {
    fn new(id: &icu_locale_core::Locale) -> Option<Self> {
        let formatter = DecimalFormatter::try_new(id.into(), Default::default()).ok()?;
        let written = |number: &str| Some(formatter.format(&number.parse::<Decimal>().ok()?).to_string());
        // The marks are read off numbers, as the formatter does not hand them out.
        let mut digits = written("1234567890")?
            .chars()
            .filter(|c| c.is_numeric())
            .collect::<Vec<_>>();
        digits.rotate_right(1);
        let between = |text: String| text.chars().find(|c| !c.is_numeric());
        let (mark, group) = (between(written("0.5")?)?, between(written("1234567")?));
        Some(Self {
            digits: digits.try_into().ok()?,
            mark,
            group,
            formatter,
        })
    }

    /// `text` as Rust reads a number, without the marks between thousands.
    fn plain(&self, text: &str) -> Option<String> {
        let mut plain = String::with_capacity(text.len());
        let mut marks = Vec::new();
        for c in text.trim().chars() {
            match c {
                // Marks of direction around a minus sign, and spaces between thousands of any width.
                '\u{200e}' | '\u{200f}' | '\u{61c}' => {}
                c if c.is_whitespace() => {}
                '-' | '\u{2212}' => plain.push('-'),
                '+' => plain.push('+'),
                c if c == self.mark || Some(c) == self.group || matches!(c, '.' | ',') => marks.push((plain.len(), c)),
                c => match self.digits.iter().position(|digit| *digit == c) {
                    Some(digit) => plain.push(char::from_digit(digit as u32, 10)?),
                    None => plain.push(c.is_ascii_digit().then_some(c)?),
                },
            }
        }
        let point = self.point(&marks, plain.len())?;
        if let Some(at) = point {
            plain.insert(at, '.');
        }
        Some(plain)
    }

    /// Which of the `marks` is that of the decimals, by its place among the `length` digits; `None` when the marks make no
    /// number.
    fn point(&self, marks: &[(usize, char)], length: usize) -> Option<Option<usize>> {
        let Some((&(last, mark), before)) = marks.split_last() else {
            return Some(None);
        };
        let ends_thousands = length == last + LAST_GROUP && Some(mark) == self.group;
        let has_point = mark == self.mark || !ends_thousands;
        let (groups, end) = if has_point { (before, last) } else { (marks, length) };
        let whole = groups.iter().all(|(_, mark)| Some(*mark) == self.group);
        let ends = groups.last().is_none_or(|(at, _)| at + LAST_GROUP == end);
        (whole && ends).then_some(has_point.then_some(last))
    }
}

impl Locale {
    fn numbers(&self) -> Option<&Numbers> {
        self.0.numbers.get_or_init(|| Numbers::new(&self.0.id)).as_ref()
    }

    /// `value` with so many digits after the point: `1 234 567,80` in Polish, `1,234,567.80` in English, in the digits of
    /// the language.
    pub fn number(&self, value: f64, decimals: usize) -> String {
        if value.is_nan() {
            return "NaN".to_owned();
        }
        if value.is_infinite() {
            return if value > 0.0 { "\u{221e}" } else { "-\u{221e}" }.to_owned();
        }
        let text = format!("{value:.*}", decimals.min(MAX_DECIMALS));
        // What rounds to nothing has no sign.
        let text = match text.strip_prefix('-') {
            Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest,
            _ => &text,
        };
        match (self.numbers(), text.parse::<Decimal>()) {
            (Some(numbers), Ok(number)) => numbers.formatter.format(&number).to_string(),
            _ => text.to_owned(),
        }
    }

    /// The number a reader wrote, with or without the marks between thousands; `None` for what is none. The keys for
    /// numbers have a point in every country, so a lone point or comma begins the decimals in every language, `1.5` in German
    /// too, unless three digits follow and thousands end there: `1.234` is a thousand in German.
    pub fn read_number(&self, text: &str) -> Option<f64> {
        let plain = match self.numbers() {
            Some(numbers) => numbers.plain(text)?,
            None => text.trim().to_owned(),
        };
        // `inf` and `1e9` are no numbers of a reader, and have letters that `plain` refused.
        plain.parse().ok()
    }

    /// What stands before the decimals: a comma in Polish, a point in English.
    pub fn decimal_mark(&self) -> char {
        self.numbers().map_or('.', |numbers| numbers.mark)
    }
}
