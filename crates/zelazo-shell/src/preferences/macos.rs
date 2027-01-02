//! The settings of macOS an application reads from its defaults database, asked through `defaults` as the accent is.

use super::Preference;

const DOUBLE_CLICK: &str = "com.apple.mouse.doubleClickThreshold";
const CARET_ON: &str = "NSTextInsertionPointBlinkPeriodOn";
const CARET_OFF: &str = "NSTextInsertionPointBlinkPeriodOff";
/// The system's own double click interval where the user never moved the slider.
const DOUBLE_CLICK_MS: u64 = 500;
/// Steady carets are made by a period of hours or longer, as the system has no switch.
const LONGEST_BLINK_MS: f64 = 60_000.0;

/// Tells what `value` says of the keys: the text of one, `None` where it was never set.
fn tell_all(value: impl Fn(&str) -> Option<String>, tell: &dyn Fn(Preference)) {
    let number = |key| {
        let text = value(key)?;
        text.trim().parse::<f64>().ok().filter(|number| number.is_finite())
    };
    let seconds = number(DOUBLE_CLICK).filter(|seconds| *seconds > 0.0);
    tell(Preference::DoubleClick(
        seconds.map_or(DOUBLE_CLICK_MS, |seconds| (seconds * 1000.0).round() as u64),
    ));
    if let Some(on) = number(CARET_ON) {
        let blinks = on > 0.0 && on < LONGEST_BLINK_MS && number(CARET_OFF) != Some(0.0);
        tell(Preference::CaretBlinks(blinks));
        if blinks {
            tell(Preference::CaretPeriod(on.round() as u64));
        }
    }
}

#[cfg(target_os = "macos")]
pub(super) fn read(tell: &dyn Fn(Preference)) {
    let value = |key: &str| {
        let output = std::process::Command::new("defaults")
            .args(["read", "-g", key])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    tell_all(value, tell);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn told(set: &[(&str, &str)]) -> Vec<Preference> {
        let told = RefCell::new(Vec::new());
        let value = |key: &str| {
            let found = set.iter().find(|(name, _)| *name == key);
            found.map(|(_, text)| format!("{text}\n"))
        };
        tell_all(value, &|preference| told.borrow_mut().push(preference));
        told.into_inner()
    }

    #[test]
    fn the_defaults_name_the_double_click_and_the_caret() {
        assert_eq!(told(&[]), [Preference::DoubleClick(500)], "nothing was ever set");
        assert_eq!(
            told(&[(DOUBLE_CLICK, "1.1"), (CARET_ON, "700"), (CARET_OFF, "300")]),
            [
                Preference::DoubleClick(1100),
                Preference::CaretBlinks(true),
                Preference::CaretPeriod(700)
            ]
        );
        let steady = [Preference::DoubleClick(500), Preference::CaretBlinks(false)];
        assert_eq!(told(&[(CARET_ON, "1000000000")]), steady);
        assert_eq!(told(&[(CARET_ON, "500"), (CARET_OFF, "0")]), steady);
    }
}
