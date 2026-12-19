//! The accent color of Windows and macOS, read once at start by asking the system's own tool (`reg`, `defaults`); neither change is watched.

use zelazo_theme::Color;

/// `reg query` prints `AccentColor    REG_DWORD    0xffd77800`, the value being 0xAABBGGRR.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "read on Windows only"))]
pub(crate) fn windows_accent(output: &str) -> Option<Color> {
    let hex = output
        .lines()
        .find(|line| line.contains("REG_DWORD"))?
        .split_whitespace()
        .last()?
        .strip_prefix("0x")?;
    let value = u32::from_str_radix(hex, 16).ok()?;
    let [_alpha, blue, green, red] = value.to_be_bytes();
    Some(Color::rgb(red, green, blue))
}

const MAC_GRAPHITE: i32 = -1;

/// The `AppleAccentColor` index of System Settings; the key is absent while the accent is the default multicolor, shown as blue.
#[cfg_attr(
    not(any(target_os = "macos", test)),
    expect(dead_code, reason = "read on macOS only")
)]
pub(crate) fn macos_accent(output: Option<&str>) -> Option<Color> {
    let index = match output {
        Some(text) => text.trim().parse::<i32>().ok()?,
        None => return Some(Color::rgb(0, 122, 255)),
    };
    Some(match index {
        MAC_GRAPHITE => Color::rgb(152, 152, 157),
        0 => Color::rgb(255, 82, 89),
        1 => Color::rgb(247, 130, 27),
        2 => Color::rgb(255, 199, 0),
        3 => Color::rgb(98, 186, 70),
        4 => Color::rgb(0, 122, 255),
        5 => Color::rgb(166, 80, 167),
        6 => Color::rgb(247, 79, 158),
        _ => return None,
    })
}

#[cfg(windows)]
pub(crate) fn read() -> Option<Color> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Microsoft\Windows\DWM", "/v", "AccentColor"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    windows_accent(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(target_os = "macos")]
pub(crate) fn read() -> Option<Color> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleAccentColor"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    macos_accent(output.status.success().then_some(text.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_dword_is_abgr() {
        let output = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\DWM\r\n    AccentColor    REG_DWORD    0xffd77800\r\n\r\n";
        assert_eq!(windows_accent(output), Some(Color::rgb(0x00, 0x78, 0xd7)));
        assert_eq!(
            windows_accent("ERROR: The system was unable to find the specified registry key"),
            None
        );
    }

    #[test]
    fn the_macos_index_names_an_accent() {
        assert_eq!(macos_accent(Some("5\n")), Some(Color::rgb(166, 80, 167)));
        assert_eq!(macos_accent(Some("-1\n")), Some(Color::rgb(152, 152, 157)));
        assert_eq!(macos_accent(None), Some(Color::rgb(0, 122, 255)));
        assert_eq!(macos_accent(Some("42")), None);
        assert_eq!(macos_accent(Some("x")), None);
    }
}
