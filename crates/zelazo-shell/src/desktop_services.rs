//! Notifications, sounds and links through the programs a desktop already has; best effort, a missing program is
//! silence. They are child processes, so no audio or D-Bus library is linked. Windows has calls of its own for the first two
//! (`windows_services.rs`).

use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

use zelazo_app::Sound;
#[cfg(not(any(target_os = "android", target_family = "wasm")))]
use zelazo_app::WebUrl;

const SOUND_THEME_DIRECTORY: &str = "/usr/share/sounds/freedesktop/stereo";
const SOUND_EXTENSION: &str = "oga";

#[cfg(not(any(target_os = "android", target_family = "wasm")))]
const DEFAULT_APP_NAME: &str = "zelazo";

/// Who a notification comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotifySender {
    /// The name shown with it; `zelazo` when empty.
    pub name: Option<String>,
    /// The desktop file (without `.desktop`) whose icon and name a notification server can show.
    pub desktop_entry: Option<String>,
}

impl NotifySender {
    #[cfg(not(any(target_os = "android", target_family = "wasm")))]
    fn notify_send_args(&self, title: &str, body: &str) -> Vec<String> {
        let name = self.name.as_deref().unwrap_or(DEFAULT_APP_NAME);
        let mut args = vec![format!("--app-name={name}")];
        if let Some(entry) = &self.desktop_entry {
            args.push(format!("--hint=string:desktop-entry:{entry}"));
        }
        args.extend(["--".to_owned(), title.to_owned(), body.to_owned()]);
        args
    }
}

#[cfg(not(any(target_os = "android", target_family = "wasm")))]
pub(crate) fn notify(sender: &NotifySender, title: &str, body: &str) {
    #[cfg(windows)]
    crate::windows_services::notify(sender.name.as_deref().unwrap_or(DEFAULT_APP_NAME), title, body);
    if cfg!(target_os = "linux") {
        run_detached(Command::new("notify-send").args(sender.notify_send_args(title, body)));
    }
}

#[cfg(not(any(target_os = "android", target_family = "wasm")))]
pub(crate) fn open_url(url: &WebUrl) {
    let mut opener = url_opener(url);
    let url = url.clone();
    // Some openers run until the browser is closed.
    std::thread::spawn(move || {
        if !run_and_wait(&mut opener) {
            log::warn!("{:?} did not open {}", opener.get_program(), url.as_str());
        }
    });
}

/// The program that hands an address to the user's browser. None of them goes through a shell, so `&` in an address
/// stays a part of it.
#[cfg(not(any(target_os = "android", target_family = "wasm")))]
fn url_opener(url: &WebUrl) -> Command {
    let mut command = if cfg!(target_os = "windows") {
        let mut rundll = Command::new("rundll32.exe");
        rundll.arg("url.dll,FileProtocolHandler");
        rundll
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    command.arg(url.as_str());
    command
}

pub(crate) fn play_sound(sound: Sound) {
    #[cfg(windows)]
    crate::windows_services::play_sound(sound);
    if !cfg!(target_os = "linux") {
        return;
    }
    let name = sound.theme_name();
    let file = PathBuf::from(SOUND_THEME_DIRECTORY).join(format!("{name}.{SOUND_EXTENSION}"));
    let mut canberra = Command::new("canberra-gtk-play");
    canberra.args(["-i", name]);
    let mut pulse = Command::new("paplay");
    pulse.arg(&file);
    let mut pipewire = Command::new("pw-play");
    pipewire.arg(&file);
    let players = [canberra, pulse, pipewire];
    std::thread::spawn(move || {
        for mut player in players {
            if run_and_wait(&mut player) {
                break;
            }
        }
    });
}

#[cfg(not(any(target_os = "android", target_family = "wasm")))]
fn run_detached(command: &mut Command) {
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    std::thread::spawn(move || drop(child.wait()));
}

/// Whether the program ran and succeeded, so the next player is tried only when this one is missing or failed.
fn run_and_wait(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_not_a_success() {
        assert!(!run_and_wait(&mut Command::new("zelazo-no-such-program")));
    }

    #[test]
    fn a_failing_program_is_not_a_success_and_a_good_one_is() {
        assert!(!run_and_wait(&mut Command::new("false")));
        assert!(run_and_wait(&mut Command::new("true")));
    }

    #[test]
    fn an_address_is_one_argument_of_the_opener() {
        let url = WebUrl::parse("https://example.org/?a=1&b=2").unwrap();
        let opener = url_opener(&url);
        assert_eq!(opener.get_args().last().unwrap(), "https://example.org/?a=1&b=2");
        #[cfg(target_os = "linux")]
        assert_eq!(opener.get_program(), "xdg-open");
    }

    #[test]
    fn sounds_have_theme_names() {
        assert_eq!(Sound::Complete.theme_name(), "complete");
    }

    #[test]
    fn a_notification_carries_the_application_name_and_desktop_entry() {
        let named = NotifySender {
            name: Some("mykrut".to_owned()),
            desktop_entry: Some("io.example.mykrut".to_owned()),
        };
        assert_eq!(
            named.notify_send_args("Copied", "-x"),
            [
                "--app-name=mykrut",
                "--hint=string:desktop-entry:io.example.mykrut",
                "--",
                "Copied",
                "-x"
            ]
        );
        assert_eq!(
            NotifySender::default().notify_send_args("t", "b"),
            ["--app-name=zelazo", "--", "t", "b"]
        );
    }
}
