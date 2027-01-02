//! `input` and `clipboard`: what a user does with the pointer, the keys and the clipboard.

use zelazo_app::{App, PointerButton, debug_up_to};
use zelazo_ir::Value;
use zelazo_test::{HarnessError, Key, KeyOutcome, Modifiers, Selector};

use super::{MOST_MESSAGE_CHARS, Server};
use crate::{
    rpc::RpcError,
    schema::{ButtonDto, ClipboardParams, ClipboardResult, InputDto, InputResult, KeyDto, ModifiersDto, ValueDto},
};

impl From<KeyDto> for Key {
    fn from(key: KeyDto) -> Self {
        match key {
            KeyDto::Tab => Self::Tab,
            KeyDto::Enter => Self::Enter,
            KeyDto::Space => Self::Space,
            KeyDto::Escape => Self::Escape,
            KeyDto::Up => Self::Up,
            KeyDto::Down => Self::Down,
            KeyDto::Left => Self::Left,
            KeyDto::Right => Self::Right,
            KeyDto::Home => Self::Home,
            KeyDto::End => Self::End,
            KeyDto::PageUp => Self::PageUp,
            KeyDto::PageDown => Self::PageDown,
            KeyDto::Backspace => Self::Backspace,
            KeyDto::Delete => Self::Delete,
            KeyDto::Insert => Self::Insert,
            KeyDto::PrintScreen => Self::PrintScreen,
            KeyDto::ContextMenu => Self::ContextMenu,
            KeyDto::Alt => Self::Alt,
            KeyDto::F(number) => Self::F(number),
            KeyDto::Char(character) => Self::Char(character),
        }
    }
}

impl From<ModifiersDto> for Modifiers {
    fn from(modifiers: ModifiersDto) -> Self {
        Self {
            shift: modifiers.shift,
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            meta: modifiers.meta,
        }
    }
}

impl From<ButtonDto> for PointerButton {
    fn from(button: ButtonDto) -> Self {
        match button {
            ButtonDto::Primary => Self::Primary,
            ButtonDto::Secondary => Self::Secondary,
            ButtonDto::Middle => Self::Middle,
        }
    }
}

impl<A: App> Server<A> {
    fn drag(
        &mut self,
        from: crate::schema::SelectorDto,
        to: crate::schema::SelectorDto,
        ms: Option<u64>,
    ) -> Result<(), HarnessError> {
        let (from, to) = (Selector::from(from), Selector::from(to));
        match ms {
            Some(ms) => self.harness.flick(from, to, ms),
            None => self.harness.drag(from, to),
        }
    }

    fn focused(&self) -> Result<Selector, HarnessError> {
        let focus = self.harness.runtime().ui().focus.clone();
        focus.map(Selector::Key).ok_or_else(|| {
            HarnessError::NoSuchNode("a focused node to type into; give a `target` or `focus` one first".to_owned())
        })
    }

    /// Every message the input led to: many come by the way (a press heard on its way down, a change of a field), and
    /// `act` knows only the one an action answers with.
    pub(super) fn input(&mut self, input: InputDto) -> Result<InputResult, RpcError> {
        let seen = self.harness.runtime().log().entries.len();
        let mut done = self.act(input)?;
        let runtime = self.harness.runtime();
        if runtime.keeps_log() {
            let taken = runtime.log().entries.get(seen..).unwrap_or_default();
            done.messages = (taken.iter())
                .map(|entry| debug_up_to(&entry.msg, MOST_MESSAGE_CHARS))
                .collect();
        }
        Ok(done)
    }

    fn act(&mut self, input: InputDto) -> Result<InputResult, RpcError> {
        let message = |msg: Option<A::Msg>| InputResult {
            messages: msg.iter().map(|m| format!("{m:?}")).collect(),
            outcome: None,
        };
        Ok(match input {
            InputDto::Click {
                target,
                modifiers,
                clicks,
            } => message(match clicks {
                Some(clicks) if clicks > 1 => self.harness.click_times(Selector::from(target), clicks)?,
                _ => self.harness.click_with(Selector::from(target), modifiers.into())?,
            }),
            InputDto::Drag { from, to, ms, button } => match button {
                ButtonDto::Primary => self.drag(from, to, ms).map(|()| message(None))?,
                other => self
                    .harness
                    .drag_with(other.into(), Selector::from(from), Selector::from(to))
                    .map(|()| message(None))?,
            },
            InputDto::Hold { target, ms } => {
                let target = Selector::from(target);
                self.harness.press_down(target.clone())?;
                self.harness.advance(ms.unwrap_or(600));
                message(self.harness.release(target)?)
            }
            InputDto::Swipe { from, to, ms } => {
                let before = self.harness.drag_scrolls_now();
                self.harness.set_drag_scrolls(true);
                let swiped = self.drag(from, to, ms);
                self.harness.set_drag_scrolls(before);
                swiped.map(|()| message(None))?
            }
            InputDto::Release { target, button } => {
                message(self.harness.button_up(Selector::from(target), button.into())?)
            }
            InputDto::ContextClick { target } => message(self.harness.context_click(Selector::from(target))?),
            InputDto::MiddleClick { target } => message(self.harness.middle_click(Selector::from(target))?),
            InputDto::BackClick { target } => {
                message(self.harness.nav_click(Selector::from(target), PointerButton::Back)?)
            }
            InputDto::ForwardClick { target } => {
                message(self.harness.nav_click(Selector::from(target), PointerButton::Forward)?)
            }
            InputDto::HoverFiles { target, paths } => {
                let paths = paths.into_iter().map(std::path::PathBuf::from).collect();
                self.harness
                    .hover_files(Selector::from(target), paths)
                    .map(|_| message(None))?
            }
            InputDto::DropFiles { target, paths } => {
                let paths = paths.into_iter().map(std::path::PathBuf::from).collect();
                self.harness
                    .drop_files(Selector::from(target), paths)
                    .map(|_| message(None))?
            }
            InputDto::Pinch {
                target,
                scale,
                rotation,
            } => message(self.harness.pinch_turn(Selector::from(target), scale, rotation)?),
            InputDto::Hover { target } => self.harness.hover(Selector::from(target)).map(|()| message(None))?,
            InputDto::PressDown { target, button } => message(match button {
                ButtonDto::Primary => self.harness.press_down(Selector::from(target)).map(|()| None)?,
                other => self
                    .harness
                    .button_down(Selector::from(target), other.into(), Modifiers::NONE)?,
            }),
            InputDto::DragOver { target } => self.harness.drag_over(Selector::from(target)).map(|()| message(None))?,
            InputDto::Pose { target, pose } => self
                .harness
                .pose(Selector::from(target), pose)
                .map(|()| message(None))?,
            InputDto::Focus { target } => self.harness.focus(Selector::from(target)).map(|()| message(None))?,
            InputDto::TypeText { target, text } => {
                let target = match target {
                    Some(target) => Selector::from(target),
                    None => self.focused()?,
                };
                self.harness.type_text(target, &text).map(|()| message(None))?
            }
            InputDto::SetValue { target, value } => self
                .harness
                .set_value(
                    Selector::from(target),
                    match value {
                        ValueDto::Number(number) => Value::Number(number),
                        ValueDto::Text(text) => Value::Text(text),
                    },
                )
                .map(|()| message(None))?,
            InputDto::Scroll { target, dx, dy } => self
                .harness
                .scroll(Selector::from(target), dx, dy)
                .map(|()| message(None))?,
            InputDto::ImePreedit {
                text,
                cursor,
                cursor_end,
            } => {
                let cursor = cursor.map(|start| (start, cursor_end.unwrap_or(start)));
                self.harness.ime_preedit(&text, cursor).map(|()| message(None))?
            }
            InputDto::ImeCommit { text } => self.harness.ime_commit(&text).map(|()| message(None))?,
            InputDto::PointerLeave => {
                self.harness.pointer_leave();
                message(None)
            }
            InputDto::KeyUp { key, modifiers } => match self.harness.release_key(key.into(), modifiers.into())? {
                Some(msg) => InputResult {
                    messages: vec![format!("{msg:?}")],
                    outcome: Some("message".to_owned()),
                },
                None => InputResult {
                    messages: Vec::new(),
                    outcome: Some("ignored".to_owned()),
                },
            },
            InputDto::Key { key, modifiers } => match self.harness.press_key(key.into(), modifiers.into())? {
                KeyOutcome::Message(msg) => InputResult {
                    messages: vec![format!("{msg:?}")],
                    outcome: Some("message".to_owned()),
                },
                KeyOutcome::FocusMoved(key) => InputResult {
                    messages: Vec::new(),
                    outcome: Some(format!("focus_moved:{key}")),
                },
                KeyOutcome::Scrolled(key) => InputResult {
                    messages: Vec::new(),
                    outcome: Some(format!("scrolled:{key}")),
                },
                KeyOutcome::Ignored => InputResult {
                    messages: Vec::new(),
                    outcome: Some("ignored".to_owned()),
                },
                KeyOutcome::Edited => InputResult {
                    messages: Vec::new(),
                    outcome: Some("edited".to_owned()),
                },
                KeyOutcome::Copied => InputResult {
                    messages: Vec::new(),
                    outcome: Some("copied".to_owned()),
                },
                KeyOutcome::CaretMoved => InputResult {
                    messages: Vec::new(),
                    outcome: Some("caret_moved".to_owned()),
                },
            },
        })
    }

    pub(super) fn clipboard(&mut self, params: ClipboardParams) -> ClipboardResult {
        if let Some(text) = params.text {
            self.harness.set_clipboard(&text);
        }
        ClipboardResult {
            text: self.harness.clipboard(),
        }
    }
}
