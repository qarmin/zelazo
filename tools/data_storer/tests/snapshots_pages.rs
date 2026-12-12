mod common;

use axum::http::StatusCode;
use common::snapshot_helpers::{json_of, send_snapshots, text_of, two_versions};
use common::{get, test_app};
use serde_json::json;

#[tokio::test]
async fn existing_uploads_of_the_original_format_are_migrated_with_a_backup_and_keep_their_address() {
    use std::sync::Arc;

    use data_storer::app::{AppState, build_router};
    use data_storer::migrate::{BACKUP_DIR, migrate};
    use data_storer::storage::Storage;

    let dir = tempfile::TempDir::new().unwrap();
    let (base, changed) = two_versions();
    let project = dir.path().join("ap");
    let id = "20261101-100000-one";
    let files = project.join(id).join("files");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(project.join("project.json"), r#"{"mode":"history"}"#).unwrap();
    std::fs::write(
        project.join(id).join("meta.json"),
        r#"{"title":"1.0 -> 1.1","created_at":"2026-11-01T10:00:00Z","size_bytes":9}"#,
    )
    .unwrap();
    std::fs::write(files.join("a.png"), &base).unwrap();
    std::fs::write(files.join("b.png"), &changed).unwrap();
    let manifest = json!({"template": {"name": "image-comparison", "version": 1, "before_label": "1.0", "after_label": "1.1",
        "items": [{"name": "home", "before": "a.png", "after": "b.png"}]}});
    std::fs::write(files.join("data_storer.json"), manifest.to_string()).unwrap();
    let book = dir.path().join("book");
    std::fs::create_dir_all(book.join("20261101-100000-x").join("files")).unwrap();
    std::fs::write(book.join("project.json"), r#"{"mode":"single"}"#).unwrap();
    std::fs::write(
        book.join("20261101-100000-x").join("meta.json"),
        r#"{"created_at":"2026-11-01T10:00:00Z","size_bytes":1}"#,
    )
    .unwrap();
    std::fs::write(book.join("20261101-100000-x").join("files").join("index.html"), "x").unwrap();

    let storage = Arc::new(Storage::open(dir.path().to_path_buf()).await.unwrap());
    let moved = migrate(&storage).await.unwrap();
    let again = migrate(&storage).await.unwrap();

    assert_eq!(moved, ["ap/20261101-100000-one"]);
    assert!(again.is_empty(), "nothing left to move");
    assert!(!project.join(id).exists());
    assert!(dir.path().join(BACKUP_DIR).exists());
    assert!(
        book.join("20261101-100000-x").join("files").join("index.html").exists(),
        "a single project is not touched"
    );
    let app = build_router(AppState {
        storage,
        max_upload_bytes: 1 << 20,
    });
    let comparisons = json_of(&app, "/api/projects/ap/comparisons").await;
    assert_eq!(comparisons[0]["id"], "1.0..1.1");
    assert_eq!(comparisons[0]["legacy_id"], id);
    let old = get(&app, &format!("/p/ap/{id}/")).await;
    assert_eq!(old.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(old.headers()["location"], "/p/ap/compare/1.0..1.1/");
    assert!(text_of(&app, "/p/ap/compare/1.0..1.1/").await.contains("home"));
}

#[tokio::test]
async fn the_project_page_lists_releases_and_commits_with_filters_and_comparisons() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [
        {"dir": "a", "rev": "r1", "tag": "v1.0", "author": "alice", "source": "manual", "rev_date": "2026-01-01T00:00:00Z"},
        {"dir": "b", "rev": "r2", "tag": "v1.1", "author": "ci-bot", "source": "ci", "rev_date": "2026-01-02T00:00:00Z"}]});
    send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &changed)]).await;
    let commit = json!({"version": 2, "auto_compare": false, "snapshots": [{"dir": "c", "rev": "feedface", "branch": "fix-x", "author": "alice"}]});
    send_snapshots(&app, "ui", &commit, &[("c/x.png", &base)]).await;

    let releases = text_of(&app, "/projects/ui").await;
    let commits = text_of(&app, "/projects/ui?tab=commits").await;
    let by_ci = text_of(&app, "/projects/ui?tab=releases&source=ci").await;

    assert!(
        releases.contains("v1.0") && releases.contains("v1.1") && !releases.contains("feedface"),
        "{releases}"
    );
    assert!(
        releases.contains("data-compare") && releases.contains("vs v1.0"),
        "{releases}"
    );
    assert!(commits.contains("feedface") && !commits.contains("value=\"r1\" data-pick"));
    assert!(
        by_ci.contains("v1.1") && !by_ci.contains("value=\"r1\" data-pick") && by_ci.contains("value=\"r2\" data-pick")
    );
    let home = text_of(&app, "/").await;
    assert!(home.contains("3 snapshots") && home.contains("1 comparison"), "{home}");
}

#[tokio::test]
async fn snapshots_without_dates_are_ordered_as_the_manifest_lists_them() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest =
        json!({"version": 2, "snapshots": [{"dir": "first", "rev": "zzz"}, {"dir": "second", "rev": "aaa"}]});

    let (_, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[("first/x.png", &base), ("second/x.png", &base)],
    )
    .await;

    assert_eq!(created["comparisons"][0]["before"], "zzz");
    assert_eq!(created["comparisons"][0]["after"], "aaa");
}

#[tokio::test]
async fn elements_sent_next_to_the_images_are_compared_in_words() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [
        {"dir": "old", "rev": "abc123", "rev_date": "2026-11-01T10:00:00+01:00"},
        {"dir": "new", "rev": "def456", "rev_date": "2026-11-02T10:00:00+01:00"},
    ]});
    let old =
        br#"{"format": 1, "elements": [{"id": "save", "kind": "button", "text": "Save", "rect": [10, 20, 100, 40]}]}"#;
    let new =
        br#"{"format": 1, "elements": [{"id": "save", "kind": "button", "text": "Save", "rect": [12, 20, 100, 40]}]}"#;
    let (status, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[
            ("old/home/a.png", &base),
            ("old/home/a.elements.json", old),
            ("old/home/b.png", &base),
            ("old/home/b.elements.json", old),
            ("old/home/c.png", &base),
            ("new/home/a.png", &base),
            ("new/home/a.elements.json", new),
            ("new/home/b.png", &base),
            ("new/home/b.elements.json", b"{"),
            ("new/home/c.png", &base),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let snapshots = json_of(&app, "/api/projects/ui/snapshots").await;
    assert_eq!(snapshots[0]["screens"], 3, "an elements file is not a screen");
    let page = text_of(&app, created["url"].as_str().unwrap()).await;
    assert!(
        page.contains("button &quot;Save&quot; (save) moved by (+2, 0) px"),
        "the pixels are the same, the description is not: {page}"
    );
    assert_eq!(page.matches("the elements file is not valid").count(), 1, "{page}");
    assert_eq!(
        page.matches("class=\"changes\"").count(),
        2,
        "c has no description: {page}"
    );
}

#[tokio::test]
async fn animation_tapes_sent_next_to_the_images_are_compared_in_words() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [
        {"dir": "old", "rev": "abc123", "rev_date": "2026-11-01T10:00:00+01:00"},
        {"dir": "new", "rev": "def456", "rev_date": "2026-11-02T10:00:00+01:00"},
    ]});
    let tape = |end: f32| {
        json!({"format": 1, "at_ms": [0, 16, 32], "animating": [true, true, false], "tracks": [
            {"path": "root/toggle", "node": "switch (toggle)", "rest": {"drawn": [0.0, 0.0, 40.0, 20.0], "fill": "#202020"},
             "looks": [{"drawn": [0.0, 0.0, 40.0, 20.0], "fill": "#404040"}, {"drawn": [0.0, 0.0, 40.0, 20.0], "fill": "#606060"},
                       {"drawn": [0.0, 0.0, end, 20.0], "fill": "#606060"}]}]})
        .to_string()
        .into_bytes()
    };
    let (old, new) = (tape(40.0), tape(48.0));
    let (status, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[
            ("old/home/a.png", &base),
            ("old/home/a.switch.tape.json", &old),
            ("old/home/a.tape.json", &old),
            ("new/home/a.png", &base),
            ("new/home/a.switch.tape.json", &new),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let snapshots = json_of(&app, "/api/projects/ui/snapshots").await;
    assert_eq!(snapshots[0]["screens"], 1, "a tape is not a screen");
    let page = text_of(&app, created["url"].as_str().unwrap()).await;
    assert!(
        page.contains("after switch: switch (toggle) moves 0-32 ms instead of 0-16 ms"),
        "the pixels are the same, the animation is not: {page}"
    );
    assert!(
        page.contains("after switch: switch (toggle) ends with width 48 px instead of 40 px"),
        "{page}"
    );
    assert!(page.contains("by itself: no tape any more"), "{page}");
    assert!(
        page.contains("<figcaption>after switch: switch (toggle) width</figcaption>"),
        "the width that differs is plotted: {page}"
    );
    assert_eq!(
        page.matches("class=\"motion-curve\"").count(),
        1,
        "only what differs: {page}"
    );
    assert!(page.contains("points=\"34.0,"), "{page}");
}
