mod common;

use axum::http::{Method, StatusCode};
use common::{Part, get, png_with, send, test_app, upload, zip_bytes};
use http_body_util::BodyExt;
use serde_json::{Value, json};

async fn send_snapshots(
    app: &axum::Router,
    project: &str,
    manifest: &Value,
    entries: &[(&str, &[u8])],
) -> (StatusCode, Value) {
    let manifest = manifest.to_string();
    let mut files: Vec<(&str, &[u8])> = vec![("data_storer.json", manifest.as_bytes())];
    files.extend_from_slice(entries);
    let archive = zip_bytes(&files);
    upload(app, project, &[Part::File("s.zip", &archive)]).await
}

async fn json_of(app: &axum::Router, uri: &str) -> Value {
    let (status, body) = send(app, Method::GET, uri, vec![]).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    serde_json::from_slice(&body).unwrap()
}

async fn text_of(app: &axum::Router, uri: &str) -> String {
    let response = get(app, uri).await;
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

fn two_versions() -> (Vec<u8>, Vec<u8>) {
    (
        png_with(100, 100, &[]),
        png_with(100, 100, &[(10, 20, 40, 50, [250, 0, 0])]),
    )
}

#[tokio::test]
async fn two_snapshots_in_one_upload_are_compared_in_the_order_of_their_dates() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [
        {"dir": "new", "rev": "def456", "tag": "v1.1.2", "rev_date": "2026-11-02T10:00:00+01:00", "author": "alice", "source": "ci"},
        {"dir": "old", "rev": "abc123", "tag": "v1.1.1", "rev_date": "2026-11-01T10:00:00+01:00"},
    ]});
    let (status, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[
            ("old/home/a.png", &base),
            ("old/home/b.png", &base),
            ("new/home/a.png", &changed),
            ("new/home/b.png", &base),
            ("new/home/c.png", &base),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["comparisons"].as_array().unwrap().len(), 1);
    let comparison = &created["comparisons"][0];
    assert_eq!(comparison["before"], "abc123");
    assert_eq!(comparison["after"], "def456");
    assert_eq!(comparison["kind"], "versions");
    assert_eq!(
        comparison["thumbnail"], "after/home/a.png",
        "the screen that changed, small enough to show as it is"
    );
    let project = text_of(&app, "/projects/ui").await;
    assert!(
        project.contains("src=\"/p/ui/compare/abc123..def456/after/home/a.png\""),
        "{project}"
    );
    let page = text_of(&app, created["url"].as_str().unwrap()).await;
    assert!(page.contains("v1.1.1") && page.contains("v1.1.2"), "{page}");
    let snapshots = json_of(&app, "/api/projects/ui/snapshots").await;
    assert_eq!(snapshots.as_array().unwrap().len(), 2);
    assert_eq!(snapshots[0]["id"], "def456", "newest first");
    assert_eq!(snapshots[0]["screens"], 3);
    assert_eq!(snapshots[0]["author"], "alice");
}

#[tokio::test]
async fn images_of_a_snapshot_are_served_through_the_comparison() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1"}, {"dir": "b", "rev": "r2"}]});
    let (_, created) = send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &changed)]).await;
    let url = created["url"].as_str().unwrap();

    let (status, bytes) = send(&app, Method::GET, &format!("{url}after/x.png"), vec![]).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, changed);
}

#[tokio::test]
async fn a_single_snapshot_is_compared_with_the_previous_one_of_its_kind() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let tagged = |rev: &str, tag: Option<&str>, date: &str| json!({"version": 2, "snapshots": [{"dir": "s", "rev": rev, "tag": tag, "rev_date": date}]});
    let (_, first) = send_snapshots(
        &app,
        "ui",
        &tagged("r1", Some("v1"), "2026-01-01T00:00:00Z"),
        &[("s/x.png", &base)],
    )
    .await;
    assert!(
        first["comparisons"].as_array().unwrap().is_empty(),
        "nothing to compare with yet"
    );
    let (_, plain) = send_snapshots(
        &app,
        "ui",
        &tagged("r2", None, "2026-01-02T00:00:00Z"),
        &[("s/x.png", &changed)],
    )
    .await;
    assert!(
        plain["comparisons"].as_array().unwrap().is_empty(),
        "a commit is not compared with a tag"
    );

    let (_, second) = send_snapshots(
        &app,
        "ui",
        &tagged("r3", Some("v2"), "2026-01-03T00:00:00Z"),
        &[("s/x.png", &changed)],
    )
    .await;

    assert_eq!(second["comparisons"][0]["before"], "r1");
    assert_eq!(second["comparisons"][0]["after"], "r3");
}

#[tokio::test]
async fn auto_compare_can_be_switched_off() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "auto_compare": false, "snapshots": [{"dir": "a", "rev": "r1"}, {"dir": "b", "rev": "r2"}]});

    let (status, created) = send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &base)]).await;

    assert_eq!(status, StatusCode::CREATED);
    assert!(created["comparisons"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn sending_a_snapshot_again_replaces_it_and_recomputes_its_comparisons() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let pair = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1", "rev_date": "2026-01-01T00:00:00Z"}, {"dir": "b", "rev": "r2", "rev_date": "2026-01-02T00:00:00Z"}]});
    let (_, first) = send_snapshots(&app, "ui", &pair, &[("a/x.png", &base), ("b/x.png", &base)]).await;
    let summary_before = first["comparisons"][0]["summary"].as_str().unwrap().to_owned();
    send(
        &app,
        Method::PUT,
        "/api/projects/ui/comparisons/r1..r2/favourite",
        Vec::new(),
    )
    .await;

    let again = json!({"version": 2, "snapshots": [{"dir": "b", "rev": "r2", "rev_date": "2026-01-02T00:00:00Z"}]});
    let (status, second) = send_snapshots(&app, "ui", &again, &[("b/x.png", &changed)]).await;

    assert_eq!(status, StatusCode::CREATED, "{second}");
    assert!(second["snapshots"][0]["replaced_at"].is_string());
    let comparisons = json_of(&app, "/api/projects/ui/comparisons").await;
    assert_eq!(comparisons.as_array().unwrap().len(), 1);
    assert_ne!(comparisons[0]["summary"].as_str().unwrap(), summary_before);
}

#[tokio::test]
async fn a_tag_sent_with_another_revision_moves() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let one =
        |rev: &str| json!({"version": 2, "auto_compare": false, "snapshots": [{"dir": "s", "rev": rev, "tag": "v1"}]});
    send_snapshots(&app, "ui", &one("old"), &[("s/x.png", &base)]).await;

    let (_, moved) = send_snapshots(&app, "ui", &one("new"), &[("s/x.png", &base)]).await;

    assert_eq!(moved["moved_tags"][0], "v1 (was on old)");
    let tagged = json_of(&app, "/api/projects/ui/snapshots?tag=v1").await;
    assert_eq!(tagged.as_array().unwrap().len(), 1);
    assert_eq!(tagged[0]["id"], "new");
    assert_eq!(
        json_of(&app, "/api/projects/ui/snapshots?tag=none").await[0]["id"],
        "old"
    );
}

#[tokio::test]
async fn keep_removes_old_untagged_snapshots_only() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    for (rev, tag, date) in [
        ("r1", Some("v1"), "2026-01-01"),
        ("r2", None, "2026-01-02"),
        ("r3", None, "2026-01-03"),
        ("r4", None, "2026-01-04"),
    ] {
        let manifest = json!({"version": 2, "auto_compare": false, "keep": 2, "snapshots": [{"dir": "s", "rev": rev, "tag": tag, "rev_date": format!("{date}T00:00:00Z")}]});
        send_snapshots(&app, "ui", &manifest, &[("s/x.png", &base)]).await;
    }

    let ids: Vec<String> = json_of(&app, "/api/projects/ui/snapshots")
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect();

    assert_eq!(
        ids,
        ["r4", "r3", "r1"],
        "the tagged one stays, the oldest untagged one goes"
    );
}

#[tokio::test]
async fn deleting_a_snapshot_deletes_its_comparisons() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1"}, {"dir": "b", "rev": "r2"}]});
    send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &base)]).await;

    let (status, body) = send(&app, Method::DELETE, "/api/projects/ui/snapshots/r1", vec![]).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["deleted_comparisons"][0],
        "r1..r2"
    );
    assert!(
        json_of(&app, "/api/projects/ui/comparisons")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        json_of(&app, "/api/projects/ui/snapshots")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn comparisons_are_made_by_hand_and_marked_as_favourite() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"version": 2, "auto_compare": false, "snapshots": [
        {"dir": "a", "rev": "r1", "rev_date": "2026-01-01T00:00:00Z"}, {"dir": "b", "rev": "r2", "rev_date": "2026-01-02T00:00:00Z"}]});
    send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &changed)]).await;

    let request = json!({"before": "r2", "after": "r1"}).to_string().into_bytes();
    let mut builder = axum::http::Request::builder()
        .method(Method::POST)
        .uri("/api/projects/ui/comparisons")
        .header("content-type", "application/json");
    builder = builder.header("accept", "application/json");
    let response = tower::ServiceExt::oneshot(app.clone(), builder.body(axum::body::Body::from(request)).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: Value = serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(
        created["id"], "r1..r2",
        "the older snapshot is the before side whatever the order given"
    );

    let body = json!({"favourite": true}).to_string().into_bytes();
    let builder = axum::http::Request::builder()
        .method(Method::PUT)
        .uri("/api/projects/ui/comparisons/r1..r2/favourite")
        .header("content-type", "application/json");
    let marked = tower::ServiceExt::oneshot(app.clone(), builder.body(axum::body::Body::from(body)).unwrap())
        .await
        .unwrap();
    assert_eq!(marked.status(), StatusCode::OK);
    assert_eq!(
        json_of(&app, "/api/projects/ui/comparisons").await[0]["favourite"],
        true
    );
}

#[tokio::test]
async fn two_implementations_of_one_revision_are_peers_in_alphabetical_order() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [
        {"dir": "svelte", "rev": "r1", "implementation": "svelte"}, {"dir": "egui", "rev": "r1", "implementation": "egui"}]});

    let (_, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[("svelte/x.png", &base), ("egui/x.png", &changed)],
    )
    .await;

    let comparison = &created["comparisons"][0];
    assert_eq!(comparison["kind"], "peers");
    assert_eq!(comparison["before_label"], "egui");
    assert_eq!(comparison["after_label"], "svelte");
}

#[tokio::test]
async fn an_upload_of_the_original_format_becomes_snapshots_and_a_comparison() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let manifest = json!({"template": {"name": "image-comparison", "version": 1, "before_label": "1.1.1", "after_label": "1.1.2",
        "items": [{"name": "home", "group": "main", "before": "a.png", "after": "b.png", "tags": ["unstable"]},
                  {"name": "extra", "after": "b.png"}]}});

    let (status, created) = send_snapshots(&app, "ap", &manifest, &[("a.png", &base), ("b.png", &changed)]).await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let snapshots = json_of(&app, "/api/projects/ap/snapshots").await;
    let ids: Vec<&str> = snapshots
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["1.1.2", "1.1.1"]);
    assert_eq!(snapshots[0]["tag"], "1.1.2");
    let page = text_of(&app, created["url"].as_str().unwrap()).await;
    assert!(page.contains("unstable") && page.contains("extra"), "{page}");
}

#[tokio::test]
async fn unknown_versions_and_single_projects_are_refused() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let (status, _) = send_snapshots(
        &app,
        "ui",
        &json!({"version": 3, "snapshots": []}),
        &[("a/x.png", &base)],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    upload(
        &app,
        "book",
        &[Part::Text("mode", "single"), Part::File("index.html", b"x")],
    )
    .await;
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1"}]});
    let (status, _) = send_snapshots(&app, "book", &manifest, &[("a/x.png", &base)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_snapshot_without_a_revision_gets_a_manual_one() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a"}]});

    let (_, created) = send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base)]).await;

    assert!(created["snapshots"][0]["rev"].as_str().unwrap().starts_with("manual-"));
    assert_eq!(created["snapshots"][0]["has_commit"], false);
}

#[tokio::test]
async fn snapshots_are_filtered_by_source_author_and_property() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "auto_compare": false, "snapshots": [
        {"dir": "a", "rev": "r1", "author": "ci-bot", "source": "ci", "properties": {"scale": "1"}},
        {"dir": "b", "rev": "r2", "author": "alice", "source": "manual", "properties": {"scale": "2"}}]});
    send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &base)]).await;

    let ci = json_of(&app, "/api/projects/ui/snapshots?source=ci").await;
    let scaled = json_of(&app, "/api/projects/ui/snapshots?property=scale:2").await;
    let by_rev = json_of(&app, "/api/projects/ui/snapshots?rev=r1&implementation=default").await;

    assert_eq!(ci.as_array().unwrap().len(), 1);
    assert_eq!(ci[0]["id"], "r1");
    assert_eq!(scaled[0]["id"], "r2");
    assert_eq!(by_rev.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_invalid_upload_of_the_original_format_stores_nothing() {
    let (app, _storage, dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"template": {"name": "image-comparison", "version": 1, "before_label": "a", "after_label": "b",
        "items": [{"name": "x", "before": "x.png", "after": "missing.png"}]}});

    let (status, body) = send_snapshots(&app, "ap", &manifest, &[("x.png", &base)]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(!dir.path().join("ap").join("snapshots").exists());
}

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
