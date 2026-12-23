//! The command palette of the gallery and the list of its shortcuts: one table of commands behind both and the keys.

use zelazo_app::{Element, Key, KeyChord, Modifiers, ViewCx};
use zelazo_theme::Builtin;
use zelazo_widgets::{
    Command, DialogButton, command_for, command_palette, dialog_buttons, dialog_with_width, shortcut_list,
};

use crate::{Gallery, MarkMsg, Msg, PAGES};

const OPEN: KeyChord = KeyChord {
    key: Key::Char('p'),
    modifiers: Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    },
};
const SHORTCUTS: KeyChord = KeyChord {
    key: Key::F(1),
    modifiers: Modifiers::NONE,
};
const SHORTCUTS_WIDTH: f32 = 600.0;
pub(crate) const MARK_READ: KeyChord = KeyChord {
    key: Key::Char('r'),
    modifiers: Modifiers::CTRL,
};
/// Ctrl with a digit goes to one of the first nine pages.
const DIGITS: std::ops::RangeInclusive<char> = '1'..='9';

/// Each command and what it does.
fn commands() -> Vec<(Command, Msg)> {
    let digits = DIGITS.map(|digit| Some(KeyChord::new(Key::Char(digit), Modifiers::CTRL)));
    let pages = PAGES
        .iter()
        .zip(digits.chain(std::iter::repeat(None)))
        .enumerate()
        .map(|(page, (name, chord))| {
            let command = Command::new(*name).group("Page");
            let command = match chord {
                Some(chord) => command.chord(chord),
                None => command,
            };
            (command, Msg::Page(page))
        });
    let themes = Builtin::ALL.iter().map(|theme| {
        let name = theme.as_str().replace('_', " ");
        (Command::new(name).group("Theme"), Msg::Theme(*theme))
    });
    pages
        .chain(themes)
        .chain([
            (
                Command::new("Find a command").group("Help").chord(OPEN),
                Msg::OpenPalette,
            ),
            (
                Command::new("Keyboard shortcuts").group("Help").chord(SHORTCUTS),
                Msg::Shortcuts(true),
            ),
            (Command::new("Reset the count").group("Controls"), Msg::ResetPresses),
            (
                Command::new("Mark all read").group("Marks").chord(MARK_READ),
                Msg::Mark(MarkMsg::Read),
            ),
        ])
        .collect()
}

impl Gallery {
    /// What a shortcut of the window means.
    pub(crate) fn shortcut(key: Key, modifiers: Modifiers) -> Option<Msg> {
        let (names, mut meant): (Vec<_>, Vec<_>) = commands().into_iter().unzip();
        let index = command_for(&names, key, modifiers)?;
        Some(meant.swap_remove(index))
    }

    pub(crate) fn palette_view(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        let names: Vec<_> = commands().into_iter().map(|(command, _)| command).collect();
        command_palette(cx, "palette", &self.palette, &names, Msg::Palette)
    }

    pub(crate) fn shortcuts_view(&self, cx: &ViewCx) -> Option<Element<Msg>> {
        self.shortcuts_shown.then(|| {
            let names: Vec<_> = commands().into_iter().map(|(command, _)| command).collect();
            let list = shortcut_list(cx, "shortcuts-list", "Keyboard shortcuts", &names);
            let close = dialog_buttons(cx, "shortcuts", None, [(DialogButton::Close, Msg::Shortcuts(false))]);
            cx.focus_on_show("shortcuts-close");
            dialog_with_width(cx, "shortcuts", "Keyboard shortcuts", SHORTCUTS_WIDTH, [list, close])
                .on_key(|key, _| (key == Key::Escape).then_some(Msg::Shortcuts(false)))
        })
    }

    /// The message of the command an input of the palette carries out.
    pub(crate) fn palette_choice(&mut self, input: zelazo_widgets::PaletteInput) -> Option<Msg> {
        let (names, mut meant): (Vec<_>, Vec<_>) = commands().into_iter().unzip();
        let index = self.palette.apply(input, &names)?;
        Some(meant.swap_remove(index))
    }
}
