use zelazo_app::{Clock, Key, Modifiers};
use zelazo_behavior::{TypeAhead, starts_with};

use crate::tree_state::typed_letter;

/// How far Page Up and Page Down move, in options.
const PAGE_STEP: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropdownInput {
    /// The trigger was pressed, or Enter, Space or Alt with an arrow on the closed one: opens the list, or closes it.
    Toggle,
    /// Escape, or a press outside the dropdown: the list closes and the choice stays.
    Close,
    /// An option was pressed, or a key moved to it while the list is closed.
    Pick(usize),
    /// A key moved to this option of the open list.
    Mark(usize),
    /// Enter or Space in the open list, or Tab out of it: what the keys marked is picked and the list closes.
    Take,
    /// A letter typed at this time of the application's clock: goes to an option by the start of its name.
    Letter { letter: char, at_ms: u64 },
}

/// Whether the list is open and which option is chosen, for applications that keep nothing better.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropdownState {
    pub open: bool,
    pub selected: Option<usize>,
    /// The option of the open list the keys are at, when they left the chosen one.
    pub marked: Option<usize>,
    /// A disabled dropdown looks muted, ignores events and never shows its list.
    pub disabled: bool,
    /// The letters typed so far.
    pub typing: TypeAhead,
}

impl DropdownState {
    /// Returns the option that was picked, if any and if it is another one than before; picking closes the list.
    /// `options` are the ones the widget shows.
    pub fn apply(&mut self, input: DropdownInput, options: &[impl AsRef<str>]) -> Option<usize> {
        match input {
            DropdownInput::Toggle => {
                let open = !self.open;
                self.close();
                self.open = open;
            }
            DropdownInput::Close => self.close(),
            DropdownInput::Mark(index) => self.marked = Some(index),
            DropdownInput::Pick(index) => return self.pick(index, options.len()),
            DropdownInput::Take => match self.marked {
                Some(index) if self.open => return self.pick(index, options.len()),
                _ => self.close(),
            },
            DropdownInput::Letter { letter, at_ms } => {
                let starts = |index: usize, typed: &str| {
                    options
                        .get(index)
                        .is_some_and(|option| starts_with(option.as_ref(), typed))
                };
                let at = self.at(options.len());
                let index = self.typing.letter(letter, at_ms, options.len(), at, starts)?;
                if self.open {
                    self.marked = Some(index);
                } else {
                    return self.pick(index, options.len());
                }
            }
        }
        None
    }

    fn close(&mut self) {
        self.open = false;
        self.marked = None;
    }

    fn pick(&mut self, index: usize, count: usize) -> Option<usize> {
        self.close();
        let news = index < count && self.selected != Some(index);
        news.then(|| *self.selected.insert(index))
    }

    /// The option the keys go on from, none when only `count` options are left and it is gone.
    pub(crate) fn at(&self, count: usize) -> Option<usize> {
        let there = |index: &usize| *index < count;
        let marked = self.marked.filter(|_| self.open).filter(there);
        marked.or(self.selected.filter(there))
    }
}

/// What the keys of the trigger mean, which keeps the focus while the list is open.
pub(crate) struct DropdownKeys {
    open: bool,
    at: Option<usize>,
    count: usize,
    clock: Clock,
}

impl DropdownKeys {
    pub fn new(state: &DropdownState, count: usize, clock: Clock) -> Self {
        Self {
            open: state.open,
            at: state.at(count),
            count,
            clock,
        }
    }

    pub fn input(&self, key: Key, modifiers: Modifiers) -> Option<DropdownInput> {
        let opens = if self.open {
            DropdownInput::Take
        } else {
            DropdownInput::Toggle
        };
        if modifiers.alt && !modifiers.ctrl && matches!(key, Key::Up | Key::Down) {
            return Some(opens);
        }
        if modifiers.ctrl || modifiers.is_command() {
            return None;
        }
        match key {
            Key::Enter | Key::Space => Some(opens),
            Key::Escape if self.open => Some(DropdownInput::Close),
            _ => {
                let at_ms = self.clock.now_ms();
                let letter = || typed_letter(key, modifiers).map(|letter| DropdownInput::Letter { letter, at_ms });
                self.step(key).map(|index| self.go_to(index)).or_else(letter)
            }
        }
    }

    fn go_to(&self, index: usize) -> DropdownInput {
        if self.open {
            DropdownInput::Mark(index)
        } else {
            DropdownInput::Pick(index)
        }
    }

    fn step(&self, key: Key) -> Option<usize> {
        let last = self.count.checked_sub(1)?;
        let from = |step: fn(usize, usize) -> usize, by| self.at.map_or(0, |at| step(at, by).min(last));
        match key {
            Key::Down => Some(from(usize::saturating_add, 1)),
            Key::Up => Some(from(usize::saturating_sub, 1)),
            Key::PageDown => Some(from(usize::saturating_add, PAGE_STEP)),
            Key::PageUp => Some(from(usize::saturating_sub, PAGE_STEP)),
            Key::Home => Some(0),
            Key::End => Some(last),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRUITS: [&str; 4] = ["Apple", "Pear", "plum", "Cherry"];

    fn state(selected: Option<usize>, open: bool) -> DropdownState {
        DropdownState {
            open,
            selected,
            ..DropdownState::default()
        }
    }

    #[test]
    fn letters_go_round_the_options_that_start_with_them() {
        let letter = |selected, letter| {
            let input = DropdownInput::Letter { letter, at_ms: 0 };
            state(selected, false).apply(input, &FRUITS)
        };
        assert_eq!(letter(Some(0), 'p'), Some(1));
        assert_eq!(letter(Some(1), 'P'), Some(2));
        assert_eq!(letter(Some(2), 'p'), Some(1), "from the top again");
        assert_eq!(letter(None, 'c'), Some(3));
        assert_eq!(letter(Some(0), 'x'), None);
    }

    #[test]
    fn toggling_closing_and_picking_keep_the_state_straight() {
        let mut state = DropdownState::default();
        state.apply(DropdownInput::Toggle, &FRUITS);
        assert!(state.open);
        assert_eq!(state.apply(DropdownInput::Pick(2), &FRUITS), Some(2));
        assert_eq!((state.open, state.selected), (false, Some(2)));
        assert_eq!(state.apply(DropdownInput::Pick(2), &FRUITS), None, "nothing new");
        assert_eq!(state.apply(DropdownInput::Pick(7), &FRUITS), None, "no such option");
        assert_eq!(state.selected, Some(2));
        state.apply(DropdownInput::Toggle, &FRUITS);
        state.apply(DropdownInput::Mark(0), &FRUITS);
        state.apply(DropdownInput::Close, &FRUITS);
        assert_eq!((state.open, state.marked, state.selected), (false, None, Some(2)));
        assert_eq!(state.apply(DropdownInput::Take, &FRUITS), None);
    }

    #[test]
    fn keys_pick_in_a_closed_list_and_mark_in_an_open_one() {
        let input = |open, selected, key, modifiers| {
            DropdownKeys::new(&state(selected, open), FRUITS.len(), Clock::default()).input(key, modifiers)
        };
        let plain = Modifiers::NONE;
        assert_eq!(input(false, Some(2), Key::Home, plain), Some(DropdownInput::Pick(0)));
        assert_eq!(input(true, Some(0), Key::End, plain), Some(DropdownInput::Mark(3)));
        assert_eq!(input(true, None, Key::PageDown, plain), Some(DropdownInput::Mark(0)));
        assert_eq!(input(true, Some(1), Key::PageDown, plain), Some(DropdownInput::Mark(3)));
        assert_eq!(input(false, Some(0), Key::Escape, plain), None);
        assert_eq!(input(false, Some(0), Key::Char('p'), Modifiers::CTRL), None);
        assert_eq!(input(false, Some(0), Key::Char('p'), Modifiers::ALT), None);
        assert_eq!(input(false, Some(0), Key::Down, Modifiers::CTRL), None);
    }
}
