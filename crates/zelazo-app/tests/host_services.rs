//! What an application asks of its host: the window size and the close hook, the zoom, notifications and sounds.

use std::sync::{Arc, Mutex, PoisonError};

use zelazo_app::{App, Element, Platform, Runtime, Sound, Task, ViewCx, WebUrl, WindowPlacement, WindowState};
use zelazo_ir::Code;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Resized(u32, u32),
    Zoom(f32),
    Done,
    AskToSave,
    Open(&'static str),
    DropPictures,
}

#[derive(Default)]
struct Probe {
    sizes: Vec<(u32, u32)>,
    closed: u32,
    placed: Option<WindowPlacement>,
    unsaved: bool,
    pictures: u32,
}

impl App for Probe {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Resized(width, height) => {
                self.sizes.push((width, height));
                Task::none()
            }
            Msg::Zoom(factor) => Task::set_zoom(factor),
            Msg::DropPictures => {
                self.pictures = 0;
                Task::none()
            }
            Msg::Open(url) => Task::open_url(url),
            Msg::AskToSave => {
                self.unsaved = false;
                Task::quit()
            }
            Msg::Done => Task::batch([Task::notify("Finished", "All done"), Task::play_sound(Sound::Complete)]),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container(format!("size-{}x{}", cx.window_size().0, cx.window_size().1))
    }

    fn window_changed(&self, window: &WindowState) -> Option<Msg> {
        Some(Msg::Resized(window.width as u32, window.height as u32))
    }

    fn on_close(&mut self, window: Option<WindowPlacement>) {
        self.closed += 1;
        self.placed = window;
    }

    fn close_requested(&self) -> Option<Msg> {
        self.unsaved.then_some(Msg::AskToSave)
    }

    fn memory_low(&self) -> Option<Msg> {
        (self.pictures > 0).then_some(Msg::DropPictures)
    }
}

#[derive(Clone, Default)]
struct Recorder {
    notes: Arc<Mutex<Vec<(String, String)>>>,
    sounds: Arc<Mutex<Vec<Sound>>>,
    opened: Arc<Mutex<Vec<WebUrl>>>,
}

impl Platform for Recorder {
    fn clipboard_text(&mut self) -> Option<String> {
        None
    }

    fn set_clipboard_text(&mut self, _: &str) {}

    fn clipboard_files(&mut self) -> zelazo_app::ClipboardFiles {
        zelazo_app::ClipboardFiles::default()
    }

    fn set_clipboard_files(&mut self, _: &zelazo_app::ClipboardFiles) {}

    fn notify(&mut self, title: &str, body: &str) {
        self.notes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((title.to_owned(), body.to_owned()));
    }

    fn play_sound(&mut self, sound: Sound) {
        self.sounds.lock().unwrap_or_else(PoisonError::into_inner).push(sound);
    }

    fn open_url(&mut self, url: &WebUrl) {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(url.clone());
    }
}

fn sized(width: f32, height: f32) -> WindowState {
    WindowState {
        width,
        height,
        ..WindowState::default()
    }
}

#[test]
fn a_window_size_change_is_a_message_once_and_not_again_for_the_same_size() {
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    assert_eq!(runtime.node().key.as_str(), "size-0x0");
    assert!(runtime.set_window(sized(800.0, 600.0)));
    assert!(!runtime.set_window(sized(800.0, 600.0)));
    assert!(runtime.set_window(sized(640.5, 480.0)));
    assert_eq!(runtime.app().sizes, [(800, 600), (640, 480)]);
    assert_eq!(runtime.node().key.as_str(), "size-640.5x480");
}

#[test]
fn the_close_hook_runs_the_application_once_per_call() {
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    runtime.close();
    assert_eq!(runtime.app().closed, 1);
}

#[test]
fn a_zoom_is_taken_by_the_window_once() {
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    assert_eq!(runtime.take_zoom(), None);
    runtime.send(Msg::Zoom(1.5));
    assert_eq!(runtime.take_zoom(), Some(1.5));
    assert_eq!(runtime.take_zoom(), None);
}

#[test]
fn a_notification_and_a_sound_reach_the_platform() {
    let recorder = Recorder::default();
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    runtime.set_platform(Box::new(recorder.clone()));
    runtime.send(Msg::Done);
    assert_eq!(
        *recorder.notes.lock().unwrap(),
        [("Finished".to_owned(), "All done".to_owned())]
    );
    assert_eq!(*recorder.sounds.lock().unwrap(), [Sound::Complete]);
}

#[test]
fn only_a_web_or_mail_address_reaches_the_platform_and_another_one_is_reported() {
    let recorder = Recorder::default();
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    runtime.set_platform(Box::new(recorder.clone()));
    runtime.send(Msg::Open("https://example.org"));
    assert_eq!(runtime.task_diagnostics().iter().count(), 0);
    runtime.send(Msg::Open("file:///etc/passwd"));
    let reported: Vec<Code> = runtime.task_diagnostics().iter().map(|report| report.code).collect();
    assert_eq!(reported, [Code::UnsafeUrl]);
    assert_eq!(
        *recorder.opened.lock().unwrap(),
        [WebUrl::parse("https://example.org").unwrap()]
    );
}

#[test]
fn the_application_learns_where_its_window_was_when_it_closes() {
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    let placement = WindowPlacement {
        width: 800,
        height: 600,
        position: Some((-20, 40)),
        maximized: true,
    };
    runtime.set_window_placement(placement);
    assert_eq!(runtime.app().placed, None);
    runtime.close();
    assert_eq!(runtime.app().placed, Some(placement));
}

#[test]
fn an_application_with_something_unsaved_hears_the_wish_to_close_and_stays_open() {
    let mut runtime = Runtime::with_inline_executor(Probe {
        unsaved: true,
        ..Probe::default()
    });
    assert!(!runtime.ask_to_close());
    assert_eq!(runtime.app().closed, 0);
    assert!(runtime.take_quit(), "the message settled it and quit");
    assert!(runtime.ask_to_close(), "nothing is left to ask about");
}

#[test]
fn an_application_told_that_memory_is_short_drops_what_it_can_make_again() {
    let mut runtime = Runtime::with_inline_executor(Probe {
        pictures: 3,
        ..Probe::default()
    });
    assert!(runtime.memory_low());
    assert_eq!(runtime.app().pictures, 0);
    assert!(!runtime.memory_low(), "nothing left to drop, nothing to tell");
}
