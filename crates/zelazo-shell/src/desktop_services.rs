//! Notifications and sounds through the programs a Linux desktop already has; best effort, a missing program is
//! silence. They are child processes, so no audio or D-Bus library is linked.

use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

use zelazo_app::Sound;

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
    if cfg!(target_os = "linux") {
        run_detached(Command::new("notify-send").args(sender.notify_send_args(title, body)));
    }
}

pub(crate) fn play_sound(sound: Sound) {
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
