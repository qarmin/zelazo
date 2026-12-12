//! Files dragged from another application onto the window. The system sends one event per file; the files of one
//! drag reach the application together, when the window has no more events waiting.

use std::path::PathBuf;

use zelazo_app::{App, FileDrop};

use super::Session;

#[derive(Debug, Default)]
pub(crate) struct DraggedFiles {
    hovered: Vec<PathBuf>,
    /// More files came over the window since the application was last told.
    hovered_news: bool,
    dropped: Vec<PathBuf>,
}

impl<A: App> Session<A> {
    pub fn file_hovered(&mut self, path: PathBuf) {
        self.files.hovered.push(path);
        self.files.hovered_news = true;
    }

    pub fn file_dropped(&mut self, path: PathBuf) {
        self.files.dropped.push(path);
    }

    pub fn files_cancelled(&mut self) {
        self.files = DraggedFiles::default();
        self.tell_files(FileDrop::Left);
    }

    /// Tells the application of the files that came or landed since the last call.
    pub fn deliver_files(&mut self) {
        if !self.files.dropped.is_empty() {
            let dropped = std::mem::take(&mut self.files.dropped);
            self.files = DraggedFiles::default();
            self.tell_files(FileDrop::Dropped(dropped));
        } else if std::mem::take(&mut self.files.hovered_news) {
            let hovered = self.files.hovered.clone();
            self.tell_files(FileDrop::Hovered(hovered));
        }
    }

    fn tell_files(&mut self, drop: FileDrop) {
        if let Err(error) = self.harness_mut().files_at_pointer(drop) {
            log::debug!("files dragged onto the window went nowhere: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use zelazo_app::{Element, Task, ViewCx};
    use zelazo_protocol::Server;
    use zelazo_test::Harness;

    use super::*;

    struct Zone(Arc<Mutex<Vec<FileDrop>>>);

    impl App for Zone {
        type Msg = FileDrop;

        fn update(&mut self, drop: FileDrop) -> Task<FileDrop> {
            self.0.lock().unwrap().push(drop);
            Task::none()
        }

        fn view(&self, _: &ViewCx) -> Element<FileDrop> {
            Element::container("zone").on_files(|drop| Some(drop.clone()))
        }
    }

    #[test]
    fn the_files_of_one_drag_arrive_together() {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let mut session = Session::new(Server::new(Harness::new(Zone(Arc::clone(&heard))).size(100, 100)));
        let (a, b) = (PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b"));
        session.file_hovered(a.clone());
        session.file_hovered(b.clone());
        session.deliver_files();
        session.deliver_files();
        session.file_dropped(a.clone());
        session.file_dropped(b.clone());
        session.deliver_files();
        session.files_cancelled();
        assert_eq!(
            *heard.lock().unwrap(),
            [
                FileDrop::Hovered(vec![a.clone(), b.clone()]),
                FileDrop::Dropped(vec![a, b]),
            ],
            "a drop ends the drag: nothing over the zone to take away"
        );
    }
}
