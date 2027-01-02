//! The settings user32 tells in a call, without the registry and without waiting.

use windows_sys::Win32::UI::{
    Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
    Input::KeyboardAndMouse::GetDoubleClickTime,
    WindowsAndMessaging::{
        GetCaretBlinkTime, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETMOUSEVANISH,
        SYSTEM_PARAMETERS_INFO_ACTION, SystemParametersInfoW,
    },
};

use super::Preference;

/// What `GetCaretBlinkTime` answers for a caret that does not blink.
const NEVER: u32 = u32::MAX;

pub(crate) fn read_now(mut tell: impl FnMut(Preference)) {
    let size = u32::try_from(size_of::<HIGHCONTRASTW>()).unwrap_or(0);
    let asked = HIGHCONTRASTW {
        cbSize: size,
        dwFlags: 0,
        lpszDefaultScheme: std::ptr::null_mut(),
    };
    if let Some(contrast) = parameter(SPI_GETHIGHCONTRAST, size, asked) {
        tell(Preference::HighContrast(contrast.dwFlags & HCF_HIGHCONTRASTON != 0));
    }
    if let Some(animated) = parameter(SPI_GETCLIENTAREAANIMATION, 0, 1_i32) {
        tell(Preference::ReducedMotion(animated == 0));
    }
    if let Some(vanishes) = parameter(SPI_GETMOUSEVANISH, 0, 1_i32) {
        tell(Preference::TypingHidesPointer(vanishes != 0));
    }
    // SAFETY: neither call takes anything.
    let (blink, double_click) = unsafe { (GetCaretBlinkTime(), GetDoubleClickTime()) };
    tell(Preference::CaretBlinks(blink != NEVER));
    if blink != 0 && blink != NEVER {
        tell(Preference::CaretPeriod(blink.into()));
    }
    if double_click != 0 {
        tell(Preference::DoubleClick(double_click.into()));
    }
}

/// `value` as the system fills it in, `None` when it does not know `action`.
fn parameter<T>(action: SYSTEM_PARAMETERS_INFO_ACTION, size: u32, mut value: T) -> Option<T> {
    // SAFETY: each action above writes the type its caller passes, whose size goes along where the action wants it.
    let known = unsafe { SystemParametersInfoW(action, size, std::ptr::from_mut(&mut value).cast(), 0) };
    (known != 0).then_some(value)
}
