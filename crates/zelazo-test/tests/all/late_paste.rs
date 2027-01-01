//! Pasting from a program that takes its time: the window goes on, and the text comes where it was asked for.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    time::Duration,
};

use zelazo_app::{
    App, ClipboardFiles, Element, Key, MemoryPlatform, Modifiers, Platform, Reading, Sound, Space, Task, ViewCx,
    WindowSpec,
};
use zelazo_ir::WindowId;
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{ElementExt, column, text_input};

type Owners = Arc<Mutex<Vec<Sender<&'static str>>>>;

/// A desktop whose clipboard is asked of another program, which answers when the test says so.
struct SlowDesktop(Owners);

impl SlowDesktop {
    fn ask(&self) -> Reading<Option<String>> {
        let (owner, answer) = channel::<&'static str>();
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(owner);
        Reading::later(move || answer.recv().ok().map(str::to_owned))
    }
}

impl Platform for SlowDesktop {
    fn clipboard_text(&mut self) -> Option<String> {
        panic!("waits for the other program")
    }

    fn read_clipboard_text(&mut self) -> Reading<Option<String>> {
        self.ask()
    }

    fn read_primary_selection(&mut self) -> Reading<Option<String>> {
        self.ask()
    }

    fn set_clipboard_text(&mut self, _: &str) {}

    fn clipboard_files(&mut self) -> ClipboardFiles {
        MemoryPlatform::default().clipboard_files()
    }

    fn set_clipboard_files(&mut self, _: &ClipboardFiles) {}

    fn notify(&mut self, _: &str, _: &str) {}

    fn play_sound(&mut self, _: Sound) {}
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    First(String),
    Second(String),
}

#[derive(Default)]
struct Form {
    first: String,
    second: String,
    tools: bool,
}

const TOOLS: WindowId = WindowId(1);

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::First(text) => self.first = text,
            Msg::Second(text) => self.second = text,
        }
        Task::none()
    }

    fn windows(&self) -> Vec<WindowSpec> {
        let tools = self.tools.then(|| WindowSpec::new(TOOLS, "Tools", 200, 120));
        tools.into_iter().collect()
    }

    fn window_view(&self, _: WindowId, cx: &ViewCx) -> Element<Msg> {
        self.view(cx)
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let first = text_input(cx, "first", "First", &self.first).build();
        let second = text_input(cx, "second", "Second", &self.second).build();
        column(
            cx,
            "root",
            Space::Md,
            [first.on_input(Msg::First), second.on_input(Msg::Second)],
        )
    }
}

fn form() -> (Harness<Form>, Owners) {
    form_of(Form::default())
}

fn form_of(form: Form) -> (Harness<Form>, Owners) {
    let owners = Owners::default();
    let mut h = Harness::new(form).size(300, 200);
    h.runtime_mut().set_platform(Box::new(SlowDesktop(Arc::clone(&owners))));
    h.focus("first").expect("a field");
    (h, owners)
}

fn paste(h: &mut Harness<Form>) -> KeyOutcome<Msg> {
    h.press_key(Key::Char('v'), Modifiers::CTRL).expect("a key")
}

/// The program asked as the `index`th answers, and the window is woken.
fn answer(h: &mut Harness<Form>, owners: &Owners, index: usize, text: &'static str) {
    let (woken, wake) = channel();
    let woken = Mutex::new(woken);
    h.runtime().inbox().set_waker(Arc::new(move || {
        let _ = woken.lock().unwrap_or_else(PoisonError::into_inner).send(());
    }));
    let asked = owners.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let sent = asked.get(index).map(|owner| owner.send(text));
    assert_eq!(sent, Some(Ok(())), "somebody reads it");
    // Nobody waits for the answer to a paste that another one replaced, so it wakes nobody.
    let replaced = index + 1 < asked.len();
    let waited = wake.recv_timeout(Duration::from_secs(if replaced { 0 } else { 10 }));
    assert_eq!(waited.is_ok(), !replaced);
    h.pump_tasks();
}

#[test]
fn a_text_that_comes_late_is_pasted_at_the_caret_after_what_was_typed_meanwhile() {
    let (mut h, owners) = form();
    assert_eq!(paste(&mut h), KeyOutcome::Ignored);
    h.key(Key::Char('a')).unwrap();
    h.pump_tasks();
    assert_eq!(h.app().first, "a", "the window does not wait");
    answer(&mut h, &owners, 0, "late");
    assert_eq!(h.app().first, "alate");
    h.pump_tasks();
    assert_eq!(h.app().first, "alate", "once");
    h.press_key(Key::Char('z'), Modifiers::CTRL).unwrap();
    assert_eq!(h.app().first, "a");
}

#[test]
fn a_late_text_goes_nowhere_once_the_focus_moved_and_only_the_last_paste_counts() {
    let (mut h, owners) = form();
    paste(&mut h);
    h.focus("second").unwrap();
    answer(&mut h, &owners, 0, "for the first");
    assert_eq!((h.app().first.as_str(), h.app().second.as_str()), ("", ""));

    paste(&mut h);
    paste(&mut h);
    answer(&mut h, &owners, 1, "asked before");
    answer(&mut h, &owners, 2, "asked last");
    assert_eq!(h.app().second, "asked last");
}

#[test]
fn a_middle_click_puts_the_caret_there_at_once_and_the_text_when_it_comes() {
    let (mut h, owners) = form();
    h.middle_click("second").unwrap();
    assert_eq!(h.runtime().ui().focus, Some("second".into()));
    answer(&mut h, &owners, 0, "selected");
    assert_eq!(h.app().second, "selected");
}

#[test]
fn a_late_text_finds_the_window_it_was_asked_for_in() {
    let (mut h, owners) = form_of(Form {
        tools: true,
        ..Form::default()
    });
    assert!(h.select_window(TOOLS));
    h.focus("second").unwrap();
    paste(&mut h);
    assert!(h.select_window(WindowId::MAIN));
    answer(&mut h, &owners, 0, "late");
    assert_eq!((h.app().first.as_str(), h.app().second.as_str()), ("", "late"));
    assert_eq!(h.active_window(), WindowId::MAIN);
}
