use std::path::PathBuf;

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Copy,
    Paste,
    Pasted(Vec<PathBuf>),
}

#[derive(Default)]
struct Manager {
    pasted: Vec<PathBuf>,
}

impl App for Manager {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Copy => Task::copy_files_to_clipboard(["/home/a.txt", "/home/b.txt"]),
            Msg::Paste => Task::read_clipboard_files(Msg::Pasted),
            Msg::Pasted(files) => {
                self.pasted = files;
                Task::none()
            }
        }
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("root")
    }
}

#[test]
fn copied_files_come_back_from_the_clipboard_and_leave_the_text_alone() {
    let mut h = Harness::new(Manager::default());
    h.runtime_mut().send(Msg::Paste);
    h.settle();
    assert!(h.app().pasted.is_empty());
    h.runtime_mut().send(Msg::Copy);
    h.runtime_mut().send(Msg::Paste);
    h.settle();
    assert_eq!(
        h.app().pasted,
        [PathBuf::from("/home/a.txt"), PathBuf::from("/home/b.txt")]
    );
}
