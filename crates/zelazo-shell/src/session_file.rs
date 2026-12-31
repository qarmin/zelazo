//! A session written to a file while the window runs (`WindowOptions::session_file`), and its summary beside it.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{File, OpenOptions},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use web_time::{Instant, SystemTime};
use zelazo_ir::WindowId;
use zelazo_test::{SESSION_FORMAT, SessionEvent, SessionLine, SessionStart, SessionSummary, SessionWindow};

pub(crate) const SESSION_ENV: &str = "ZELAZO_SESSION";
/// A window left animating for days stops here instead of filling the disk.
const LARGEST_FILE: u64 = 256 << 20;

pub(crate) struct SessionFile {
    path: PathBuf,
    file: BufWriter<File>,
    began: Instant,
    written: u64,
    unsent: bool,
    windows: BTreeMap<WindowId, SessionWindow>,
    summary: SessionSummary,
    /// The disk refused or the file is full: nothing more is written, the window goes on.
    over: bool,
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    PathBuf::from(name)
}

/// A new file only its owner reads: what was typed into the application is in it.
fn private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

impl SessionFile {
    /// A file already there is kept as `FILE.old`.
    pub(crate) fn begin(path: &Path, title: &str) -> io::Result<Self> {
        match std::fs::rename(path, beside(path, ".old")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let epoch = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let mut session = Self {
            path: path.to_owned(),
            file: BufWriter::new(private(path)?),
            began: Instant::now(),
            written: 0,
            unsent: false,
            windows: BTreeMap::new(),
            summary: SessionSummary::default(),
            over: false,
        };
        let start = SessionStart {
            format: SESSION_FORMAT,
            title: title.to_owned(),
            epoch_s: epoch.map_or(0, |since| since.as_secs()),
            debug_build: cfg!(debug_assertions),
        };
        session.put(session.began, WindowId::MAIN, SessionEvent::Start(start));
        Ok(session)
    }

    pub(crate) fn put(&mut self, at: Instant, window: WindowId, what: SessionEvent) {
        if self.over {
            return;
        }
        let at_ms = u64::try_from(at.saturating_duration_since(self.began).as_millis()).unwrap_or(u64::MAX);
        let line = SessionLine { at_ms, window, what };
        let result = serde_json::to_string(&line).map_err(io::Error::from).and_then(|text| {
            self.written += text.len() as u64 + 1;
            writeln!(self.file, "{text}")
        });
        self.summary.add(&line);
        self.unsent = true;
        self.stop_after(result);
        if self.written > LARGEST_FILE && !self.over {
            self.over = true;
            log::warn!(target: "zelazo", "the session in {} is full and ends here", self.path.display());
        }
    }

    /// Written when it is not as it was.
    pub(crate) fn window(&mut self, id: WindowId, window: SessionWindow) {
        if self.windows.get(&id) != Some(&window) {
            self.windows.insert(id, window.clone());
            self.put(Instant::now(), id, SessionEvent::Window(window));
        }
    }

    /// Before the window sleeps: a process killed meanwhile leaves everything in the file.
    pub(crate) fn send(&mut self) {
        if std::mem::take(&mut self.unsent) {
            let result = self.file.flush();
            self.stop_after(result);
        }
    }

    fn stop_after(&mut self, result: io::Result<()>) {
        if let Err(error) = result
            && !std::mem::replace(&mut self.over, true)
        {
            log::warn!(target: "zelazo", "the session in {} ends here: {error}", self.path.display());
        }
    }
}

impl Drop for SessionFile {
    fn drop(&mut self) {
        self.put(Instant::now(), WindowId::MAIN, SessionEvent::End);
        self.send();
        let summary = beside(&self.path, ".txt");
        // Taken away first, so a summary of a session before does not stay with other rights.
        drop(std::fs::remove_file(&summary));
        let written = private(&summary).and_then(|mut file| write!(file, "{}", self.summary));
        match written {
            Ok(()) => log::info!(target: "zelazo", "the session is in {}", self.path.display()),
            Err(error) => log::warn!(target: "zelazo", "no summary in {}: {error}", summary.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::{App, Element, Task, ViewCx};
    use zelazo_protocol::Server;
    use zelazo_test::{FrameCauses, FrameEnd, Harness, Painted, Reason};

    use super::*;
    use crate::Session;

    /// Longer than a busy machine holds up the rest of the frame, whose slowest part is the one told.
    const WAIT_MS: u64 = 300;

    struct Slow;

    #[derive(Clone, Debug)]
    enum Msg {
        Wait(u64),
        Note(String),
    }

    impl App for Slow {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) -> Task<Msg> {
            match msg {
                Msg::Wait(ms) => std::thread::sleep(std::time::Duration::from_millis(ms)),
                Msg::Note(text) => drop(text),
            }
            Task::none()
        }

        fn view(&self, _cx: &ViewCx) -> Element<Msg> {
            zelazo_widgets::label("root", "slow")
        }
    }

    fn frame(session: &mut Session<Slow>) {
        session.paint().unwrap();
        let mut causes = FrameCauses::default();
        causes.add_reason(Reason::Message);
        session.count_frame(Some(Painted::default()), FrameEnd::Shown, causes);
    }

    #[test]
    fn a_session_tells_of_its_messages_and_slow_frames_also_when_it_was_cut_off() {
        let dir = std::env::temp_dir().join(format!("zelazo-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("run.jsonl");
        std::fs::write(&path, "the one before").unwrap();
        let mut session = Session::new(Server::new(Harness::new(Slow)));
        session.begin_file(&path, "slow");
        frame(&mut session);
        session.harness_mut().send(Msg::Wait(WAIT_MS));
        frame(&mut session);
        session.harness_mut().send(Msg::Note("x".repeat(9000)));
        frame(&mut session);
        session.write_updates();
        assert!(!session.needs_frame(), "writing would keep an idle window drawing");

        let mut text = std::fs::read_to_string(&path).unwrap();
        assert!(text.len() < 9000, "a long message is cut");
        text.push_str("{\"at_ms\":9,\"wh");
        let cut_off = SessionSummary::read(text.as_bytes()).unwrap();
        assert_eq!(
            (cut_off.frames(), cut_off.messages("Wait"), cut_off.messages("Note")),
            (3, 1, 1)
        );
        assert!(
            (cut_off.slowest().iter()).any(|(_, frame)| frame.message.contains("in `update` for Wait")),
            "{cut_off}"
        );

        assert!(cut_off.to_string().contains("cut off"), "{cut_off}");

        session.into_server();
        let written = std::fs::read_to_string(beside(&path, ".txt")).unwrap();
        assert!(
            written.contains(&format!("Wait({WAIT_MS}) (sent directly)")),
            "{written}"
        );
        assert!(
            written.contains("        3  message\n"),
            "the frames by their cause: {written}"
        );
        // On a busy machine the thread may be held up in the middle of the short one.
        let took = |line: &str| line.split_whitespace().nth(1).and_then(|ms| ms.parse::<f64>().ok());
        assert!(
            (written.lines().filter(|line| line.contains("Note("))).all(|line| took(line).is_some_and(|ms| ms >= 1.0)),
            "a message that took no time has no line of its own: {written}"
        );
        let kept = std::fs::read_to_string(beside(&path, ".old")).unwrap();
        assert_eq!(kept, "the one before");
        let whole = std::fs::read_to_string(&path).unwrap();
        assert_eq!(SessionSummary::read(whole.as_bytes()).unwrap().to_string(), written);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_is_no_session_or_of_another_format_is_refused() {
        let read = |text: &str| SessionSummary::read(text.as_bytes()).unwrap_err().to_string();
        assert!(read("").contains("no session"));
        assert!(read("hello\nthere").contains("line 1"));
        let start = |format: u32| {
            format!(
                r#"{{"at_ms":0,"what":{{"start":{{"format":{format},"title":"","epoch_s":0,"debug_build":true}}}}}}"#
            )
        };
        assert!(read(&start(SESSION_FORMAT + 1)).contains("format"));
        assert!(read(&format!("{}\nbroken\n{}", start(SESSION_FORMAT), start(SESSION_FORMAT))).contains("line 2"));
    }

    #[test]
    fn a_place_that_cannot_be_written_leaves_the_window_without_a_session() {
        let mut session = Session::new(Server::new(Harness::new(Slow)));
        session.begin_file(Path::new("/no/such/directory/run.jsonl"), "slow");
        frame(&mut session);
        session.write_updates();
        assert!(session.harness_mut().take_update_records().is_empty());
    }
}
