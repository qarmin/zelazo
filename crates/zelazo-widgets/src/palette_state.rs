use zelazo_app::{Key, KeyChord, Modifiers};

use crate::{
    combo_state::{ComboMove, moved},
    fuzzy::{FuzzyMatch, fuzzy_match},
};

/// A command a [`command_palette`](fn@crate::command_palette) offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub(crate) label: String,
    pub(crate) group: String,
    pub(crate) chord: Option<KeyChord>,
}

impl Command {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            group: String::new(),
            chord: None,
        }
    }

    /// Where it belongs, such as the menu it is in: shown muted beside it and searched too.
    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = group.into();
        self
    }

    /// The shortcut that does the same without the palette, shown as keys; the application listens for it itself.
    #[must_use]
    pub fn chord(mut self, chord: KeyChord) -> Self {
        self.chord = Some(chord);
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    /// What is searched: the label first, so a match there counts as the start of the text.
    fn searched(&self) -> String {
        format!("{} {}", self.label, self.group)
    }
}

/// The command a pressed key is the shortcut of, by its place, so that one table of commands serves the palette and
/// the keys (`Element::on_shortcut`).
pub fn command_for(commands: &[Command], key: Key, modifiers: Modifiers) -> Option<usize> {
    let pressed = KeyChord::new(key, modifiers);
    commands.iter().position(|command| command.chord == Some(pressed))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteInput {
    Text(String),
    Move(ComboMove),
    /// This command was pressed, by its place among all of them.
    Pick(usize),
    /// Enter: the marked command.
    Enter,
    Close,
}

/// A command the typed text finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its place among all commands.
    pub index: usize,
    /// Bytes of its label, then of its group after a space.
    pub matched: FuzzyMatch,
}

/// What a [`command_palette`](fn@crate::command_palette) shows: whether it is open, what was typed and which command is
/// marked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaletteState {
    open: bool,
    text: String,
    marked: Option<usize>,
    /// Changes when the marked command has to come into view.
    reveals: u64,
}

impl PaletteState {
    /// Opens it with nothing typed and the first command marked.
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            reveals: self.reveals + 1,
            ..Self::default()
        };
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn reveals(&self) -> u64 {
        self.reveals
    }

    /// The commands the text finds, the best first; all of them in their own order while nothing is typed.
    pub(crate) fn found(&self, commands: &[Command]) -> Vec<Found> {
        let mut found: Vec<Found> = commands
            .iter()
            .enumerate()
            .filter_map(|(index, command)| {
                let matched = fuzzy_match(&self.text, &command.searched())?;
                Some(Found { index, matched })
            })
            .collect();
        found.sort_by_key(|found| -found.matched.score);
        found
    }

    /// The row of the marked command, the first one unless the arrows went elsewhere.
    pub(crate) fn marked_row(&self, found: &[Found]) -> usize {
        self.marked
            .and_then(|marked| found.iter().position(|found| found.index == marked))
            .unwrap_or(0)
    }

    /// The command to carry out, by its place in `commands`; the palette is closed then.
    pub fn apply(&mut self, input: PaletteInput, commands: &[Command]) -> Option<usize> {
        match input {
            PaletteInput::Text(text) => {
                self.text = text;
                self.marked = None;
                self.reveals += 1;
                None
            }
            PaletteInput::Move(step) => {
                let found = self.found(commands);
                let row = moved(Some(self.marked_row(&found)), step, found.len());
                self.marked = found.get(row).map(|found| found.index);
                self.reveals += 1;
                None
            }
            PaletteInput::Pick(index) => {
                self.open = false;
                (index < commands.len()).then_some(index)
            }
            PaletteInput::Enter => {
                let found = self.found(commands);
                let index = found.get(self.marked_row(&found))?.index;
                self.open = false;
                Some(index)
            }
            PaletteInput::Close => {
                self.open = false;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands() -> Vec<Command> {
        ["New file", "Save", "Save all", "Close"]
            .into_iter()
            .map(|label| Command::new(label).group("File"))
            .chain([Command::new("Wrap lines").group("View")])
            .collect()
    }

    fn typed(text: &str) -> PaletteState {
        let mut state = PaletteState::default();
        state.open();
        state.apply(PaletteInput::Text(text.to_owned()), &commands());
        state
    }

    fn labels(state: &PaletteState) -> Vec<String> {
        let commands = commands();
        let found = state.found(&commands).into_iter();
        found.map(|found| commands[found.index].label.clone()).collect()
    }

    #[test]
    fn the_text_finds_commands_by_label_and_group_the_best_first() {
        assert_eq!(
            labels(&typed("")),
            ["New file", "Save", "Save all", "Close", "Wrap lines"]
        );
        assert_eq!(labels(&typed("sa")), ["Save", "Save all"]);
        assert_eq!(labels(&typed("view")), ["Wrap lines"]);
        assert_eq!(labels(&typed("file cl")), ["Close"]);
        assert!(labels(&typed("zzz")).is_empty());
    }

    #[test]
    fn enter_takes_the_first_or_the_one_the_arrows_marked() {
        let commands = commands();
        assert_eq!(typed("wl").apply(PaletteInput::Enter, &commands), Some(4));
        let mut state = typed("sa");
        state.apply(PaletteInput::Move(ComboMove::Next), &commands);
        assert_eq!(state.apply(PaletteInput::Enter, &commands), Some(2));
        assert!(!state.is_open());
        let mut state = typed("");
        state.apply(PaletteInput::Move(ComboMove::Previous), &commands);
        assert_eq!(
            state.apply(PaletteInput::Enter, &commands),
            Some(4),
            "round past the start"
        );
    }

    #[test]
    fn enter_on_nothing_found_keeps_it_open() {
        let mut state = typed("zzz");
        assert_eq!(state.apply(PaletteInput::Move(ComboMove::Next), &commands()), None);
        assert_eq!(state.apply(PaletteInput::Enter, &commands()), None);
        assert!(state.is_open());
    }

    #[test]
    fn it_opens_empty_again() {
        let mut state = typed("sa");
        assert_eq!(state.apply(PaletteInput::Close, &commands()), None);
        state.open();
        assert_eq!((state.text(), state.marked), ("", None));
    }
}
