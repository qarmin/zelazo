//! What an application asks of its host: the window size and the close hook, the zoom, notifications and sounds.

use std::sync::{Arc, Mutex, PoisonError};

use zelazo_app::{App, Element, Platform, Runtime, Sound, Task, ViewCx};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Resized(u32, u32),
    Zoom(f32),
    Done,
}

#[derive(Default)]
struct Probe {
    sizes: Vec<(u32, u32)>,
    closed: u32,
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
            Msg::Done => Task::batch([Task::notify("Finished", "All done"), Task::play_sound(Sound::Complete)]),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        Element::container(format!("size-{}x{}", cx.window_size().0, cx.window_size().1))
    }

    fn window_resized(&self, width: f32, height: f32) -> Option<Msg> {
        Some(Msg::Resized(width as u32, height as u32))
    }

    fn on_close(&mut self) {
        self.closed += 1;
    }
}

#[derive(Clone, Default)]
struct Recorder {
    notes: Arc<Mutex<Vec<(String, String)>>>,
    sounds: Arc<Mutex<Vec<Sound>>>,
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
}

#[test]
fn a_window_size_change_is_a_message_once_and_not_again_for_the_same_size() {
    let mut runtime = Runtime::with_inline_executor(Probe::default());
    assert_eq!(runtime.node().key.as_str(), "size-0x0");
    assert!(runtime.set_window_size(800.0, 600.0));
    assert!(!runtime.set_window_size(800.0, 600.0));
    assert!(runtime.set_window_size(640.5, 480.0));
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
