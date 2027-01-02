//! Text input in a browser: a hidden `<textarea>` takes the focus while a text field of the application has it, so that
//! composition (input methods), soft keyboards and dead keys work, which a bare canvas does not offer. What it receives
//! becomes the same operations as a native input method's events (`ShellEvent::WebText`); the keys that are not part
//! of a composition go on to the canvas, where winit turns them into key events as it does for a physical keyboard.

use std::{cell::Cell, rc::Rc};

use web_sys::{
    ClipboardEvent, CompositionEvent, Event, FocusEvent, HtmlCanvasElement, HtmlTextAreaElement, InputEvent,
    KeyboardEvent, KeyboardEventInit,
    wasm_bindgen::{JsCast, closure::Closure},
};
use winit::event_loop::EventLoopProxy;
use zelazo_layout::Rect;

use super::ShellEvent;
use crate::options::ShellError;

/// What the page's input element tells the session.
#[derive(Debug)]
pub(crate) enum WebText {
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
}

/// `keyCode` of keydown events that belong to a composition or to a soft keyboard that gives its text through `input`.
const KEY_CODE_PROCESSING: u32 = 229;

pub(crate) struct WebInput {
    field: HtmlTextAreaElement,
    wanted: Rc<Cell<bool>>,
    /// The application has the text of the composition already, which the browser still holds.
    finished: Rc<Cell<bool>>,
}

impl WebInput {
    pub fn new(canvas: &HtmlCanvasElement, proxy: &EventLoopProxy<ShellEvent>) -> Result<Self, ShellError> {
        let failed = |what: &str| ShellError::Window(format!("the page has no {what} for text input"));
        let document = canvas.owner_document().ok_or_else(|| failed("document"))?;
        let field: HtmlTextAreaElement = document
            .create_element("textarea")
            .map_err(|_| failed("input element"))?
            .unchecked_into();
        for (name, value) in [
            ("autocapitalize", "off"),
            ("autocomplete", "off"),
            ("autocorrect", "off"),
            ("spellcheck", "false"),
            ("aria-hidden", "true"),
            ("tabindex", "-1"),
        ] {
            let _ = field.set_attribute(name, value);
        }
        let style = field.style();
        for (name, value) in [
            ("position", "fixed"),
            ("left", "0"),
            ("top", "0"),
            ("width", "1px"),
            ("height", "1px"),
            ("opacity", "0"),
            ("padding", "0"),
            ("border", "0"),
            ("pointer-events", "none"),
            // Under 16 px iOS zooms the page when the field gets the focus.
            ("font-size", "16px"),
        ] {
            let _ = style.set_property(name, value);
        }
        let parent = canvas.parent_node().ok_or_else(|| failed("parent of the canvas"))?;
        parent
            .append_child(&field)
            .map_err(|_| failed("place for the input element"))?;
        let wanted = Rc::new(Cell::new(false));
        let finished = Rc::new(Cell::new(false));
        listen(&field, canvas, proxy, &wanted, &finished);
        Ok(Self {
            field,
            wanted,
            finished,
        })
    }

    /// The application finished the composition: the browser ends it too, and what it then gives is not typed again.
    pub fn forget_composition(&self) {
        self.finished.set(true);
        let _ = self.field.blur();
    }

    /// A text field has the focus (`area`: its caret in pixels of the window and the page's pixel ratio) or no longer has it.
    pub fn set_area(&self, area: Option<(Rect, f64)>) {
        self.wanted.set(area.is_some());
        let Some((caret, scale)) = area else {
            let _ = self.field.blur();
            return;
        };
        let style = self.field.style();
        let _ = style.set_property("left", &format!("{}px", f64::from(caret.x) / scale));
        let _ = style.set_property("top", &format!("{}px", f64::from(caret.y) / scale));
        let _ = self.field.focus();
    }
}

fn listen(
    field: &HtmlTextAreaElement,
    canvas: &HtmlCanvasElement,
    proxy: &EventLoopProxy<ShellEvent>,
    wanted: &Rc<Cell<bool>>,
    finished: &Rc<Cell<bool>>,
) {
    let tell = {
        let proxy = proxy.clone();
        move |text: WebText| drop(proxy.send_event(ShellEvent::WebText(text)))
    };
    let paste_keys = Rc::new(Cell::new(None::<Modifiers>));
    for kind in ["keydown", "keyup"] {
        let (canvas, paste_keys) = (canvas.clone(), Rc::clone(&paste_keys));
        on(field, kind, move |event: KeyboardEvent| {
            if event.is_composing() || event.key_code() == KEY_CODE_PROCESSING {
                return;
            }
            // The browser's own paste gives the text; the key goes to the application after it (see `paste` below).
            let other_script = !event.key().is_ascii() && event.code() == "KeyV";
            let pastes = other_script || event.key().eq_ignore_ascii_case("v");
            if (event.ctrl_key() || event.meta_key()) && pastes {
                if event.type_() == "keydown" {
                    paste_keys.set(Some(Modifiers::of(&event)));
                }
                return;
            }
            event.prevent_default();
            forward_key(&canvas, &event.type_(), &event);
        });
    }
    on(field, "paste", {
        let (canvas, paste_keys) = (canvas.clone(), paste_keys);
        move |event: ClipboardEvent| {
            event.prevent_default();
            let text = event.clipboard_data().and_then(|data| data.get_data("text/plain").ok());
            crate::web_clipboard::remember(text.unwrap_or_default());
            let keys = paste_keys.take().unwrap_or(Modifiers {
                ctrl: true,
                meta: false,
            });
            for kind in ["keydown", "keyup"] {
                dispatch_key(&canvas, kind, "v", "KeyV", keys);
            }
        }
    });
    on(field, "compositionstart", {
        let finished = Rc::clone(finished);
        move |_: CompositionEvent| finished.set(false)
    });
    on(field, "compositionupdate", {
        let (tell, finished) = (tell.clone(), Rc::clone(finished));
        move |event: CompositionEvent| {
            if finished.get() {
                return;
            }
            let text = event.data().unwrap_or_default();
            let end = text.len();
            tell(WebText::Preedit(text, Some((end, end))));
        }
    });
    on(field, "compositionend", {
        let (tell, field, finished) = (tell.clone(), field.clone(), Rc::clone(finished));
        move |event: CompositionEvent| {
            if finished.take() {
                field.set_value("");
                return;
            }
            tell(WebText::Preedit(String::new(), None));
            if let Some(text) = event.data().filter(|text| !text.is_empty()) {
                tell(WebText::Commit(text));
            }
            field.set_value("");
        }
    });
    on(field, "input", {
        let (canvas, field) = (canvas.clone(), field.clone());
        move |event: InputEvent| {
            if event.is_composing() {
                return;
            }
            match event.input_type().as_str() {
                "deleteContentBackward" => press(&canvas, "Backspace"),
                "insertLineBreak" | "insertParagraph" => press(&canvas, "Enter"),
                _ => {
                    if let Some(text) = event.data().filter(|text| !text.is_empty()) {
                        tell(WebText::Commit(text));
                    }
                }
            }
            field.set_value("");
        }
    });
    // The canvas loses the focus to the field, which winit would report as the window losing it.
    on(field, "focus", {
        let canvas = canvas.clone();
        move |_: Event| {
            if let Ok(event) = Event::new("focus") {
                drop(canvas.dispatch_event(&event));
            }
        }
    });
    on(field, "blur", {
        let canvas = canvas.clone();
        move |event: FocusEvent| {
            let canvas_target: &web_sys::EventTarget = canvas.as_ref();
            let to_canvas = event.related_target().is_some_and(|target| target == *canvas_target);
            if !to_canvas && let Ok(event) = Event::new("blur") {
                drop(canvas.dispatch_event(&event));
            }
        }
    });
    // A press on the canvas takes the focus back from the field while a text field of the application still has it.
    on(canvas, "pointerup", {
        let (field, wanted) = (field.clone(), Rc::clone(wanted));
        move |_: Event| {
            if wanted.get() {
                let _ = field.focus();
            }
        }
    });
}

fn on<E: JsCast + 'static>(target: &web_sys::EventTarget, kind: &str, mut handle: impl FnMut(E) + 'static) {
    let closure = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        if let Ok(event) = event.dyn_into::<E>() {
            handle(event);
        }
    });
    let _ = target.add_event_listener_with_callback(kind, closure.as_ref().unchecked_ref());
    // The listeners live as long as the page.
    closure.forget();
}

#[derive(Clone, Copy)]
struct Modifiers {
    ctrl: bool,
    meta: bool,
}

impl Modifiers {
    fn of(event: &KeyboardEvent) -> Self {
        Self {
            ctrl: event.ctrl_key(),
            meta: event.meta_key(),
        }
    }
}

fn forward_key(canvas: &HtmlCanvasElement, kind: &str, event: &KeyboardEvent) {
    let init = KeyboardEventInit::new();
    init.set_key(&event.key());
    init.set_code(&event.code());
    init.set_ctrl_key(event.ctrl_key());
    init.set_shift_key(event.shift_key());
    init.set_alt_key(event.alt_key());
    init.set_meta_key(event.meta_key());
    init.set_repeat(event.repeat());
    send_key(canvas, kind, &init);
}

fn dispatch_key(canvas: &HtmlCanvasElement, kind: &str, key: &str, code: &str, modifiers: Modifiers) {
    let init = KeyboardEventInit::new();
    init.set_key(key);
    init.set_code(code);
    init.set_ctrl_key(modifiers.ctrl);
    init.set_meta_key(modifiers.meta);
    send_key(canvas, kind, &init);
}

fn send_key(canvas: &HtmlCanvasElement, kind: &str, init: &KeyboardEventInit) {
    init.set_bubbles(true);
    init.set_cancelable(true);
    if let Ok(event) = KeyboardEvent::new_with_keyboard_event_init_dict(kind, init) {
        drop(canvas.dispatch_event(&event));
    }
}

fn press(canvas: &HtmlCanvasElement, key: &str) {
    let none = Modifiers {
        ctrl: false,
        meta: false,
    };
    for kind in ["keydown", "keyup"] {
        dispatch_key(canvas, kind, key, key, none);
    }
}
