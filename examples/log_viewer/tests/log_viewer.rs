use std::time::Duration;

use zelazo_app::Key;
use zelazo_example_log_viewer::{
    LIST_KEY, LogViewer, Msg,
    feed::{Feed, Level},
    run, still,
};
use zelazo_test::Harness;
use zelazo_theme::TextScale;

fn shown_lines(h: &mut Harness<LogViewer>) -> Vec<String> {
    let tree = h.tree().expect("a frame");
    let list = tree
        .nodes
        .iter()
        .find(|n| n.key.as_str() == LIST_KEY)
        .expect("the list")
        .rect;
    tree.nodes
        .iter()
        .filter(|n| n.key.as_str().starts_with("line-") && n.rect.y >= list.y && n.rect.bottom() <= list.bottom() + 0.5)
        .filter_map(|n| n.text.clone())
        .collect()
}

#[test]
fn the_filter_and_the_level_switches_narrow_the_lines() {
    let mut h = Harness::new(still(2_300)).size(1000, 600);
    h.type_text("filter", "upload").unwrap();
    assert_eq!(
        h.app().shown.len(),
        2_300,
        "nothing filtered before the pause after the last keystroke"
    );
    h.advance(150);
    assert_eq!(h.app().filter, "upload");
    assert!(h.app().shown.len() < 2_300 && !h.app().shown.is_empty());
    assert!(shown_lines(&mut h).iter().all(|line| line.contains("upload")));
    h.send(Msg::Filter(String::new()));
    h.advance(150);
    h.click("level-info").unwrap();
    h.click("level-debug").unwrap();
    assert!(h.app().shown.iter().all(|&i| h.app().lines[i].level >= Level::Warn));
    assert_eq!(h.app().shown.len(), 2_300 / 23 * 3);
    h.assert_clean();
}

#[test]
fn letters_typed_beside_the_filter_go_into_it() {
    let mut h = Harness::new(still(2_300)).size(1000, 600);
    h.click("level-debug").unwrap();
    for letter in "upload".chars() {
        h.key(Key::Char(letter)).unwrap();
    }
    assert_eq!(h.text("filter").as_deref(), Some("upload"));
}

#[test]
fn a_live_feed_appends_every_tick_and_following_shows_the_newest_line() {
    let mut viewer = LogViewer::new(None);
    viewer.tick = Duration::ZERO;
    let mut h = Harness::new(viewer).size(1000, 600);
    h.send(Msg::Arrived(Vec::new(), Feed::Synthetic { next: 0, per_tick: 400 }));
    for _ in 0..3 {
        assert_eq!(h.runtime_mut().pump(), 1, "each tick schedules the next");
    }
    assert_eq!(h.app().lines.len(), 1_200);
    let last = shown_lines(&mut h).last().cloned().unwrap();
    assert!(last.contains("#1199"), "{last}");

    h.scroll(LIST_KEY, 0.0, -100.0).unwrap();
    let above = shown_lines(&mut h).last().cloned().unwrap();
    h.runtime_mut().pump();
    assert_eq!(h.app().lines.len(), 1_600);
    assert_eq!(
        shown_lines(&mut h).last(),
        Some(&above),
        "scrolled away: the view stays"
    );
    h.click("follow").unwrap();
    assert!(shown_lines(&mut h).last().unwrap().contains("#1599"));
    h.runtime_mut().pump();
    assert!(
        shown_lines(&mut h).last().unwrap().contains("#1999"),
        "and follows again"
    );
    h.assert_clean();
}

#[test]
fn the_command_line_writes_a_picture() {
    let dir = std::env::temp_dir().join(format!("zelazo-log-viewer-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log.png");
    assert!(
        run(["--png", path.to_str().unwrap(), "--lines", "50"].map(String::from))
            .unwrap()
            .starts_with("wrote")
    );
    let light = dir.join("light.png");
    run(["--png", light.to_str().unwrap(), "--lines", "50", "--theme", "light"].map(String::from)).unwrap();
    assert_ne!(
        std::fs::read(&path).unwrap(),
        std::fs::read(&light).unwrap(),
        "--theme is not dropped"
    );
    std::fs::remove_dir_all(&dir).unwrap();
    run(["--bogus".to_owned()]).unwrap_err();
}

#[test]
fn the_controls_wrap_in_a_narrow_window() {
    let mut h = Harness::new(still(50)).size(360, 600);
    h.assert_clean();
    let counts = h.rect("counts").unwrap();
    assert!(counts.x + counts.width <= 360.0, "{counts:?}");
}

#[test]
fn a_line_of_a_larger_system_text_shows_whole() {
    let mut h = Harness::new(still(2_300)).size(1000, 600);
    for scale in [1.0, 1.5, 2.0] {
        h.set_text_scale(TextScale::new(scale).expect("a scale"));
        let theme = h.runtime().theme().clone();
        let line = theme.typography["mono"].line_height;
        let row = h.rect("line-2299").unwrap().y - h.rect("line-2298").unwrap().y;
        assert!(line <= row, "at {scale}: a line of {line} in a row of {row}");
    }
}
