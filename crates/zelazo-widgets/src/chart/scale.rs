//! Round ticks along an axis, and numbers as short text.

/// Steps smaller than this part of their value cannot be told apart from it.
const LEAST_RELATIVE_STEP: f64 = 8.0 * f64::EPSILON;
/// Digits after the point of a value from 1 up.
const DECIMALS: i32 = 3;
/// What needs more digits after the point is written with an exponent.
const MOST_DECIMALS: i32 = 7;
/// From here on whole thousands are written as k, then millions as M and so on.
const LEAST_SHORTENED: f64 = 10_000.0;
/// And from here on with an exponent.
const LEAST_LARGE: f64 = 1e15;
const THOUSAND: f64 = 1000.0;
const UNITS: [&str; 4] = ["T", "G", "M", "k"];

/// The least and the largest of the values that are numbers, or 0 to 1 when none is.
pub(super) fn extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (min, max) = values
        .filter(|value| value.is_finite())
        .fold((f64::MAX, f64::MIN), |(min, max), value| {
            (min.min(value), max.max(value))
        });
    if min > max { (0.0, 1.0) } else { (min, max) }
}

/// About `count` round values (steps of 1, 2 or 5 times a power of ten) that cover `min..=max`.
pub fn nice_ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if !(min.is_finite() && max.is_finite()) {
        return Vec::new();
    }
    // Values this close would get ticks that are the same number.
    let least = (min.abs().max(max.abs()) * LEAST_RELATIVE_STEP * count.max(1) as f64).max(f64::MIN_POSITIVE);
    let (low, high) = if max - min >= least {
        (min, max)
    } else {
        let room = least.max(1.0);
        ((min - room).max(f64::MIN), (min + room).min(f64::MAX))
    };
    let count = count.max(1) as f64;
    let raw = high / count - low / count;
    let magnitude = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * magnitude)
        .find(|step| *step >= raw)
        .unwrap_or(10.0 * magnitude);
    // Whole multiples of the step: adding steps up would collect rounding errors (0.20000000000000007).
    let (first, last) = ((low / step).floor() as i64, (high / step).ceil() as i64);
    (first..=last)
        .map(|multiple| (multiple as f64 * step).clamp(f64::MIN, f64::MAX))
        .collect()
}

/// How far along `low..=high` a value is, 0 to 1 inside of it.
pub(super) fn fraction(value: f64, low: f64, high: f64) -> f64 {
    // Halves, as the whole range of an axis may be larger than the largest number.
    let range = (high / 2.0 - low / 2.0).max(f64::MIN_POSITIVE);
    (value / 2.0 - low / 2.0) / range
}

/// Where the first digit of a number stands: 0 for 1 to 10, -3 for 0.001 to 0.01.
fn magnitude(value: f64) -> i32 {
    value.abs().log10().floor() as i32
}

/// Three digits and an exponent.
fn scientific(value: f64) -> String {
    let text = format!("{value:.2e}");
    match text.split_once('e') {
        Some((digits, exponent)) => format!("{}e{exponent}", digits.trim_end_matches('0').trim_end_matches('.')),
        None => text,
    }
}

fn trimmed(value: f64, decimals: i32) -> String {
    let text = format!("{value:.*}", usize::try_from(decimals).unwrap_or(0));
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

/// A value as short text: three digits after the point, or as many as a smaller number needs for three of its own,
/// no trailing zeros, whole thousands from 10 000 as k, then as M, G and T,
/// and an exponent for what is very small or very large.
pub fn tick_label(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return if value == 0.0 {
            "0".to_owned()
        } else {
            value.to_string()
        };
    }
    if value.abs() >= LEAST_LARGE {
        return scientific(value);
    }
    if value.abs() >= LEAST_SHORTENED {
        let mut unit = THOUSAND.powi(UNITS.len() as i32);
        for name in UNITS {
            let scaled = value / unit;
            if scaled.abs() >= 1.0 && scaled.fract() == 0.0 {
                return format!("{scaled}{name}");
            }
            unit /= THOUSAND;
        }
    }
    let decimals = DECIMALS.max(DECIMALS - 1 - magnitude(value));
    if decimals > MOST_DECIMALS {
        return scientific(value);
    }
    trimmed(value, decimals)
}

/// The labels of the ticks of one axis, each different from its neighbours: values far from zero with small steps
/// between them get the digits that tell them apart.
pub(super) fn axis_labels(ticks: &[f64]) -> Vec<String> {
    let step = step(ticks);
    let decimals = -magnitude(step);
    ticks
        .iter()
        .map(|value| {
            if step < 1.0 && (DECIMALS..=MOST_DECIMALS).contains(&decimals) {
                trimmed(*value, decimals)
            } else {
                tick_label(*value)
            }
        })
        .collect()
}

fn step(ticks: &[f64]) -> f64 {
    match ticks {
        [first, second, ..] if second > first => second - first,
        _ => 1.0,
    }
}

/// A value read between the ticks: one digit more than they have, one at least.
pub(super) fn reading(value: f64, ticks: &[f64]) -> String {
    // The difference of two ticks may be a little less than the step.
    let decimals = 1 - magnitude(step(ticks) * 1.001);
    if decimals > MOST_DECIMALS {
        return tick_label(value);
    }
    trimmed(value, decimals.max(1))
}

/// The largest binary unit of bytes that `most` holds at least one of.
pub(super) fn byte_unit(most: f64) -> (f64, &'static str) {
    let mut unit = (1.0, "B");
    for name in ["KiB", "MiB", "GiB", "TiB", "PiB"] {
        if most.abs() < unit.0 * 1024.0 {
            break;
        }
        unit = (unit.0 * 1024.0, name);
    }
    unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_told_in_the_largest_unit_they_fill() {
        assert_eq!(byte_unit(1023.0), (1.0, "B"));
        assert_eq!(byte_unit(1024.0), (1024.0, "KiB"));
        assert_eq!(byte_unit(3.0e9).1, "GiB");
        assert_eq!(byte_unit(1e40).1, "PiB");
    }

    #[test]
    fn ticks_are_round_and_cover_the_data() {
        assert_eq!(nice_ticks(0.0, 10.0, 5), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(nice_ticks(3.2, 97.0, 5), [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        assert_eq!(nice_ticks(-0.3, 0.4, 4), [-0.4, -0.2, 0.0, 0.2, 0.4]);
        assert_eq!(
            nice_ticks(5.0, 5.0, 4),
            [4.0, 4.5, 5.0, 5.5, 6.0],
            "one value gets room around it"
        );
        assert!(nice_ticks(f64::NAN, 1.0, 4).is_empty());
    }

    #[test]
    fn ticks_of_numbers_at_the_ends_of_what_a_float_holds_are_a_few_different_numbers() {
        let nanoseconds = 1.7e18;
        for (min, max) in [
            (nanoseconds, nanoseconds),
            (nanoseconds, nanoseconds + 256.0),
            (f64::MIN, f64::MAX),
            (f64::MAX, f64::MAX),
            (0.0, 5e-324),
            (0.0, 1e-300),
        ] {
            let ticks = nice_ticks(min, max, 5);
            assert!((2..=12).contains(&ticks.len()), "{min} to {max}: {ticks:?}");
            assert!(ticks.is_sorted_by(|a, b| a < b), "{min} to {max}: {ticks:?}");
            let (low, high) = (ticks[0], ticks[ticks.len() - 1]);
            assert!(low <= min && high >= max, "{min} to {max}: {ticks:?}");
            for value in [min, max] {
                let at = fraction(value, low, high);
                assert!((0.0..=1.0).contains(&at), "{value} is at {at} of {ticks:?}");
            }
        }
    }

    #[test]
    fn labels_are_short() {
        let labels = [0.2, 40.0, -0.0, 20_000.0, 0.30000000000000004, 12_345.0, 1.23456].map(tick_label);
        assert_eq!(labels, ["0.2", "40", "0", "20k", "0.3", "12345", "1.235"]);
        let labels = [3e6, 1.5e6, -2e9, 5e12, f64::NAN, f64::NEG_INFINITY].map(tick_label);
        assert_eq!(labels, ["3M", "1500k", "-2G", "5T", "NaN", "-inf"]);
        let labels = [0.0002, 0.00015, 0.0123456, 0.000025, 2e-9, -1.25e-12, 1.7e18].map(tick_label);
        assert_eq!(
            labels,
            ["0.0002", "0.00015", "0.0123", "0.000025", "2e-9", "-1.25e-12", "1.7e18"]
        );
    }

    #[test]
    fn no_two_ticks_of_an_axis_have_the_same_label() {
        for (min, max) in [
            (0.0, 0.0005),
            (1.0001, 1.0004),
            (0.0, 0.7),
            (0.0, 1e-9),
            (0.0, 4e7),
            (-3.0, 0.002),
        ] {
            let labels = axis_labels(&nice_ticks(min, max, 5));
            assert!(labels.windows(2).all(|pair| pair[0] != pair[1]), "{labels:?}");
        }
        assert_eq!(axis_labels(&[1.0, 1.0001, 1.0002]), ["1", "1.0001", "1.0002"]);
        assert_eq!(axis_labels(&[5.0]), ["5"]);
        assert!(axis_labels(&[]).is_empty());
    }

    #[test]
    fn a_reading_has_a_digit_more_than_the_ticks() {
        assert_eq!(reading(61.2345, &[0.0, 20.0]), "61.2");
        assert_eq!(reading(60.0, &[0.0, 20.0]), "60");
        assert_eq!(reading(0.4213, &[0.0, 0.2]), "0.42");
        assert_eq!(reading(0.000_234_5, &[0.0, 0.0001]), "0.00023");
        assert_eq!(reading(2.346e-9, &[0.0, 1e-9]), "2.35e-9");
        assert_eq!(reading(5.0, &[]), "5");
    }
}
