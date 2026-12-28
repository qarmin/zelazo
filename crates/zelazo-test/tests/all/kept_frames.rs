//! Frames kept from before (`keep_frames`): what flickered, seen after the screen looks right again.

use std::time::Duration;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NodeKey;
use zelazo_test::{DamageKind, Harness, HarnessError, KeptFrame, Reason};
use zelazo_theme::Color;
use zelazo_widgets::{button, column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Reload { takes_ms: u64 },
    Loaded,
    Count,
}

#[derive(Default)]
struct Files {
    loading: bool,
    count: u32,
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Reload { takes_ms } => {
                self.loading = true;
                return Task::after(Duration::from_millis(takes_ms), Msg::Loaded);
            }
            Msg::Loaded => self.loading = false,
            Msg::Count => self.count += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let files = if self.loading { "No files" } else { "notes.txt" };
        column(
            cx,
            "page",
            Space::Md,
            [
                label("files", files),
                label("count", self.count.to_string()),
                button(cx, "add", "Add").on_press(Msg::Count),
            ],
        )
    }
}

const RELOAD: Msg = Msg::Reload { takes_ms: 16 };

fn keeping(most: usize) -> Harness<Files> {
    let mut h = Harness::new(Files::default()).size(200, 160);
    h.keep_frames(most).expect("frames are kept");
    h
}

fn reload(h: &mut Harness<Files>, takes_ms: u64) {
    h.send(Msg::Reload { takes_ms });
    h.frame().expect("a frame");
    h.advance(takes_ms);
    h.frame().expect("a frame");
}

fn flickered(frames: &[KeptFrame]) -> Vec<Vec<&str>> {
    let names = |frame: &'_ KeptFrame| frame.flickered.len();
    assert!(frames.iter().all(|frame| names(frame) <= frame.changed_nodes));
    frames
        .iter()
        .map(|frame| frame.flickered.iter().map(NodeKey::as_str).collect())
        .collect()
}

#[test]
fn a_node_that_changed_for_a_moment_is_named_after_it_is_gone() {
    let mut h = keeping(10);
    reload(&mut h, 16);
    let frames = h.kept_frames().unwrap();
    assert_eq!(flickered(&frames), [vec![], vec!["files"], vec![]]);
    let [first, wrong, right] = frames.as_slice() else {
        panic!("three frames: {frames:?}")
    };
    assert!(first.changed.is_empty() && first.causes.reasons.contains(&Reason::Window));
    assert_eq!((wrong.at_ms, right.at_ms), (first.at_ms, first.at_ms + 16));
    assert_eq!(wrong.causes.messages[0].name, "Reload");
    assert_eq!(right.changed, [NodeKey::new("files")]);
}

#[test]
fn a_kept_picture_is_the_screen_as_it_was() {
    let mut h = keeping(10);
    let right = h.frame().unwrap().clone();
    h.send(RELOAD);
    let wrong = h.frame().unwrap().clone();
    h.advance(16);
    let frames = h.kept_frames().unwrap();
    assert_eq!(h.kept_picture(frames[1].number).unwrap().data(), wrong.data());
    assert_eq!(h.kept_picture(frames[2].number).unwrap().data(), right.data());
    assert_ne!(wrong.data(), right.data());
    assert_eq!(h.frame().unwrap().data(), right.data(), "the screen is untouched");
    assert_eq!(h.kept_scene(frames[1].number).unwrap().size, (200, 160));
}

#[test]
fn another_node_that_changes_meanwhile_hides_no_flicker() {
    let mut h = keeping(10);
    h.send(RELOAD);
    h.frame().unwrap();
    h.send(Msg::Count);
    h.frame().unwrap();
    h.advance(16);
    let frames = h.kept_frames().unwrap();
    assert_eq!(flickered(&frames), [vec![], vec!["files"], vec![], vec![]]);
}

#[test]
fn a_change_that_stays_a_while_is_no_flicker() {
    let mut h = keeping(10);
    reload(&mut h, 1000);
    assert_eq!(
        flickered(&h.kept_frames().unwrap()),
        [vec![], vec![], Vec::<&str>::new()]
    );
}

#[test]
fn what_the_user_takes_back_is_no_flicker() {
    let mut h = keeping(20);
    h.hover("add").unwrap();
    h.frame().unwrap();
    h.pointer_leave();
    let frames = h.kept_frames().unwrap();
    assert!(frames.iter().any(|frame| frame.changed.contains(&NodeKey::new("add"))));
    assert!(flickered(&frames).iter().all(Vec::is_empty), "{frames:?}");
}

#[test]
fn only_the_last_frames_are_kept_and_none_that_changed_nothing() {
    let mut h = keeping(2);
    for _ in 0..4 {
        h.send(Msg::Count);
        h.frame().unwrap();
    }
    let kept = h.kept_frames().unwrap();
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].number, h.frames_rendered());

    h.runtime_mut().refresh();
    h.frame().unwrap();
    assert_eq!(h.kept_frames().unwrap(), kept, "a frame with the same picture");

    h.keep_frames(1).unwrap();
    assert_eq!(h.kept_frames().unwrap().len(), 1);
    assert!(matches!(
        h.kept_picture(1),
        Err(HarnessError::NoKeptFrame { number: 1, .. })
    ));
    h.keep_frames(0).unwrap();
    assert_eq!((h.keeps_frames(), h.kept_frames().unwrap()), (0, Vec::new()));
}

/// Lines come faster than they can be read: only the last three are shown.
#[derive(Default)]
struct Log {
    lines: usize,
    notice: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum LogMsg {
    Lines(usize),
    Notice(bool),
}

impl App for Log {
    type Msg = LogMsg;

    fn update(&mut self, msg: LogMsg) -> Task<LogMsg> {
        match msg {
            LogMsg::Lines(more) => self.lines += more,
            LogMsg::Notice(shown) => self.notice = shown,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<LogMsg> {
        let last = (self.lines.saturating_sub(3)..self.lines)
            .map(|line| label(&format!("line-{line}"), format!("Line {line}")));
        let notice = self.notice.then(|| label("notice", "Reconnecting"));
        column(cx, "log", Space::Sm, last.chain(notice))
    }
}

fn flickered_in_log(messages: [LogMsg; 3]) -> Vec<String> {
    let mut h = Harness::new(Log::default()).size(200, 160);
    h.keep_frames(10).expect("frames are kept");
    for message in messages {
        h.send(message);
        h.frame().expect("a frame");
    }
    let frames = h.kept_frames().expect("the frames");
    let keys = frames.iter().flat_map(|frame| &frame.flickered);
    keys.map(|key| key.as_str().to_owned()).collect()
}

#[test]
fn a_row_that_passes_by_is_no_flicker_and_a_notice_that_flashes_is() {
    let passing = [LogMsg::Lines(3), LogMsg::Lines(3), LogMsg::Lines(3)];
    assert_eq!(flickered_in_log(passing), Vec::<String>::new());
    let flash = [LogMsg::Lines(3), LogMsg::Notice(true), LogMsg::Notice(false)];
    assert_eq!(flickered_in_log(flash), ["notice"]);
}

#[test]
fn a_frame_of_another_window_background_alone_repaints_all_and_is_kept() {
    let mut h = keeping(10);
    let mut theme = h.runtime().theme().clone();
    theme.color.insert("background".to_owned(), Color::rgb(200, 30, 30));
    h.set_theme(theme);
    let stats = h.stats().unwrap();
    assert_eq!((stats.damage, stats.damage_area_percent), (DamageKind::Full, 100.0));
    let kept = h.kept_frames().unwrap();
    assert_eq!(kept.len(), 2, "{kept:?}");
    let picture = h.kept_picture(kept[1].number).unwrap();
    assert_eq!(picture.pixel(199, 159), Some([200, 30, 30, 255]));
}
