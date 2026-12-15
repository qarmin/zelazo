mod common;

use axum::http::{Method, StatusCode};
use common::{
    Part, send,
    snapshot_helpers::{json_of, send_snapshots, text_of, two_versions},
    test_app, upload,
};
use http_body_util::BodyExt;
use serde_json::{Value, json};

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
async fn modes_keep_two_snapshots_of_one_revision_apart_and_are_filtered_by_any_property() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "auto_compare": false, "snapshots": [
        {"dir": "a", "rev": "r1", "implementation": "ui", "modes": {"theme": "dark"}, "properties": {"window": "1100x900"}},
        {"dir": "b", "rev": "r1", "implementation": "ui", "modes": {"theme": "light"}, "properties": {"window": "1100x900"}}]});
    send_snapshots(&app, "ui", &manifest, &[("a/x.png", &base), ("b/x.png", &base)]).await;

    let all = json_of(&app, "/api/projects/ui/snapshots").await;
    let dark = json_of(&app, "/api/projects/ui/snapshots?prop.theme=dark").await;
    let both = json_of(&app, "/api/projects/ui/snapshots?prop.theme=light&prop.window=1100x900").await;
    let none = json_of(&app, "/api/projects/ui/snapshots?prop.theme=light&prop.window=other").await;
    let grouped = json_of(&app, "/api/projects/ui/snapshots?group_by=theme").await;
    let page = text_of(&app, "/projects/ui?tab=commits&prop.theme=dark&group_by=theme").await;

    assert_eq!(all.as_array().unwrap().len(), 2);
    assert_eq!(dark.as_array().unwrap().len(), 1);
    assert_eq!(dark[0]["id"], "ui--r1--theme-dark");
    assert_eq!(dark[0]["properties"]["theme"], "dark");
    assert_eq!(both[0]["id"], "ui--r1--theme-light");
    assert!(none.as_array().unwrap().is_empty());
    assert_eq!(grouped["dark"].as_array().unwrap().len(), 1);
    assert_eq!(grouped["light"].as_array().unwrap().len(), 1);
    assert!(page.contains("theme = dark"));
    assert!(!page.contains("ui--r1--theme-light"));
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
async fn screen_filters_become_selects_of_one_comparison_page() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, changed) = two_versions();
    let screens = br#"{"home/a--dark": {"filters": {"theme": "dark"}}, "home/a--light": {"filters": {"theme": "light", "scale": "2"}}}"#;
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1"}, {"dir": "b", "rev": "r2"}]});
    let (status, created) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[
            ("a/home/a--dark.png", &base),
            ("a/home/a--light.png", &base),
            ("a/screens.json", screens),
            ("b/home/a--dark.png", &changed),
            ("b/home/a--light.png", &base),
            ("b/screens.json", screens),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    let page = text_of(&app, created["url"].as_str().unwrap()).await;
    for expected in [
        "data-filter-key=\"theme\"",
        "data-filter-key=\"scale\"",
        "<option value=\"dark\">dark</option>",
        "<option value=\"light\">light</option>",
        "data-filters=\"{&quot;theme&quot;:&quot;dark&quot;}\"",
    ] {
        assert!(page.contains(expected), "{expected} missing in {page}");
    }
}

#[tokio::test]
async fn invalid_screen_filters_are_refused() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (base, _) = two_versions();
    let manifest = json!({"version": 2, "snapshots": [{"dir": "a", "rev": "r1"}]});
    let screens = br#"{"x": {"filters": {"theme": "two words"}}}"#;

    let (status, _) = send_snapshots(
        &app,
        "ui",
        &manifest,
        &[("a/x.png", &base), ("a/screens.json", screens)],
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}
