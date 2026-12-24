use zelazo_app::{AnyMsg, DispatchError, EventData, Typed, WindowPicture};
use zelazo_ir::{Code, Diagnostic, NodeKey};

use crate::{cause::Reason, error::HarnessError, harness::HarnessCore};

impl HarnessCore {
    /// Delivers an event to a node, then types what the update asked to be typed into the focused node.
    pub(crate) fn dispatch(&mut self, key: &NodeKey, data: &EventData) -> Result<AnyMsg, HarnessError> {
        let msg = self.runtime.dispatch_any(key, data)?;
        self.apply_typed()?;
        Ok(msg)
    }

    /// [`HarnessCore::dispatch`] of what the pointer did: a handler that wants nothing of it is no error, and there is
    /// no message then.
    pub(crate) fn tell(&mut self, key: &NodeKey, data: &EventData) -> Result<Option<AnyMsg>, HarnessError> {
        let sent = self.dispatch(key, data);
        self.dirty.add(Reason::Pointer);
        match sent {
            Ok(msg) => Ok(Some(msg)),
            Err(HarnessError::Dispatch(DispatchError::Rejected { .. })) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Input an update asked for (`Task::type_text`, `Task::press_key`) goes to the node with the focus the way a
    /// keyboard's does; without such a node, or when it takes no text, it is dropped.
    pub(crate) fn apply_typed(&mut self) -> Result<(), HarnessError> {
        self.type_what_was_asked()?;
        // What the update did with its picture is there before the caller looks; a picture asked for with a picture
        // waits for the next frame.
        if self.runtime.wants_window_picture() {
            self.render_frame()?;
            self.give_window_picture()?;
            self.dirty.add(Reason::View);
            self.type_what_was_asked()?;
        }
        Ok(())
    }

    /// An update asked for the picture of the frame drawn after it (`Task::window_picture`): it gets the reference
    /// frame that is current.
    pub(crate) fn give_window_picture(&mut self) -> Result<(), HarnessError> {
        self.paint_if_missing()?;
        let Some(frame) = self.rendered.as_ref().and_then(|rendered| rendered.frame.as_ref()) else {
            return Ok(());
        };
        let picture = WindowPicture {
            width: frame.width(),
            height: frame.height(),
            rgba: frame.data().into(),
        };
        self.runtime.give_window_picture(&picture);
        Ok(())
    }

    pub(crate) fn type_what_was_asked(&mut self) -> Result<(), HarnessError> {
        while let Some(typed) = self.runtime.take_typed() {
            match typed {
                Typed::Text(text) => {
                    let Some((focus, _)) = self.focused() else {
                        continue;
                    };
                    match self.type_into(&focus, &text) {
                        Ok(()) | Err(HarnessError::NotATextField(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
                Typed::Key(key, modifiers) => {
                    self.press_key(key, modifiers)?;
                }
                Typed::Blur => {
                    self.runtime.blur();
                    self.dirty.add(Reason::Keyboard);
                }
                Typed::Select { key, anchor, caret } => {
                    let value = self.runtime.node().find(&key).and_then(|node| match &node.state.value {
                        Some(zelazo_ir::Value::Text(value)) => Some(value.clone()),
                        _ => None,
                    });
                    if let Some(value) = value {
                        let (anchor, caret) = (
                            zelazo_behavior::char_to_byte(&value, anchor),
                            zelazo_behavior::char_to_byte(&value, caret),
                        );
                        self.runtime.ui_mut().set_caret(&key, caret, anchor);
                        self.dirty.add(Reason::Keyboard);
                    }
                }
                Typed::Focus(key) => match self.focus(&key) {
                    Err(HarnessError::NoSuchNode(_) | HarnessError::Dispatch(DispatchError::UnknownNode(_))) => {
                        let message = format!("Task::focus asked for {key}, which no node of the view has");
                        self.runtime.report(
                            Diagnostic::new(Code::UnknownFocusKey, message)
                                .hint("check the key against the view built after the update that asks for it"),
                        );
                    }
                    // A disabled node stays silent, as an element.focus() on one is in a browser.
                    Ok(()) | Err(HarnessError::Dispatch(_)) => {}
                    Err(error) => return Err(error),
                },
            }
        }
        Ok(())
    }
}
