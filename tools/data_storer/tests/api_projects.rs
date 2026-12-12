mod common;

use axum::http::{Method, StatusCode};
use common::*;
#[tokio::test]
async fn single_project_is_served_at_a_stable_address_and_replaced_by_every_upload() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let build = |version: &str| {
        zip_bytes(&[
            (
                "storybook/data_storer.json",
                br#"{"mode": "single", "title": "develop"}"#,
            ),
            (
                "storybook/index.html",
                format!("<a href=\"ui/\">{version}</a>").as_bytes(),
            ),
            ("storybook/ui/index.html", format!("ui {version}").as_bytes()),
            ("storybook/favicon.svg", b"<svg/>"),
        ])
    };

    let (status, first) = upload(&app, "sb", &[Part::File("a.zip", &build("one"))]).await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert_eq!(first["url"], "/p/sb/");
    let (_, second) = upload(&app, "sb", &[Part::File("b.zip", &build("two"))]).await;

    assert_eq!(second["url"], "/p/sb/");
    assert_eq!(second["pruned"], serde_json::json!([first["id"]]));
    assert_eq!(location(&get(&app, "/p/sb").await), "/p/sb/");
    assert_eq!(
        send(&app, Method::GET, "/p/sb/", vec![]).await.1,
        b"<a href=\"ui/\">two</a>"
    );
    assert_eq!(send(&app, Method::GET, "/p/sb/ui/", vec![]).await.1, b"ui two");
    assert_eq!(location(&get(&app, "/p/sb/ui").await), "/p/sb/ui/");
    assert_eq!(send(&app, Method::GET, "/p/sb/favicon.svg", vec![]).await.1, b"<svg/>");
    let id = second["id"].as_str().unwrap();
    assert_eq!(
        send(&app, Method::GET, &format!("/p/sb/{id}/ui/"), vec![]).await.1,
        b"ui two"
    );
    let (_, list) = send(&app, Method::GET, "/projects/sb", vec![]).await;
    assert!(String::from_utf8(list).unwrap().contains("One instance"));
}

#[tokio::test]
async fn history_project_address_shows_its_uploads() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    upload(
        &app,
        "screens",
        &[Part::Text("title", "first"), Part::File("index.html", b"1")],
    )
    .await;
    upload(
        &app,
        "screens",
        &[Part::Text("title", "second"), Part::File("index.html", b"2")],
    )
    .await;

    let (status, page) = send(&app, Method::GET, "/p/screens", vec![]).await;

    assert_eq!(status, StatusCode::OK);
    let page = String::from_utf8(page).unwrap();
    assert!(page.contains("first") && page.contains("second") && page.contains("2 uploads side by side"));
    assert_eq!(location(&get(&app, "/p/screens/").await), "/p/screens");
    assert_eq!(
        get(&app, "/p/screens/not-an-upload/").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(send(&app, Method::GET, "/p/screens/latest/", vec![]).await.1, b"2");
}

#[tokio::test]
async fn project_mode_is_fixed_by_its_first_upload() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    upload(
        &app,
        "sb",
        &[Part::Text("mode", "single"), Part::File("index.html", b"1")],
    )
    .await;

    let (status, body) = upload(
        &app,
        "sb",
        &[Part::Text("mode", "history"), Part::File("index.html", b"2")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("`single` project"), "{body}");

    let (status, inherited) = upload(&app, "sb", &[Part::File("index.html", b"3")]).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(inherited["url"], "/p/sb/");

    let (status, body) = upload(&app, "sb", &[Part::Text("keep", "2"), Part::File("index.html", b"4")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = upload(
        &app,
        "other",
        &[Part::Text("mode", "sometimes"), Part::File("index.html", b"x")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn image_comparison_shows_the_compensated_view_unless_the_sender_asks_for_raw() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let picture = png_with(8, 8, &[]);
    let lone_pixel = png_with(8, 8, &[(3, 3, 4, 4, [0, 0, 0])]);
    let items = r#"{"name": "a", "before": "a.png", "after": "b.png"}"#;
    for (project, manifest, view, summary) in [
        (
            "compensated",
            comparison_manifest(items),
            "compensated",
            "0 changed, 1 similar",
        ),
        (
            "raw",
            comparison_manifest(items).replace(r#""version": 1,"#, r#""version": 1, "default_view": "raw","#),
            "raw",
            "1 changed (max 1.56%)",
        ),
    ] {
        let archive = zip_bytes(&[
            ("data_storer.json", manifest.as_bytes()),
            ("a.png", &picture),
            ("b.png", &lone_pixel),
        ]);
        let (status, created) = upload(
            &app,
            project,
            &[Part::Text("mode", "single"), Part::File("r.zip", &archive)],
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "{created}");
        assert!(created["summary"].as_str().unwrap().starts_with(summary), "{created}");
        let (_, page) = send(&app, Method::GET, &format!("/p/{project}/"), vec![]).await;
        let page = String::from_utf8(page).unwrap();
        assert!(
            page.contains(&format!("class=\"cmp-root\" data-view=\"{view}\"")),
            "{project}"
        );
        assert!(page.contains("data-view-choice=\"raw\""));
        assert!(page.contains("data-status-raw=\"changed\""));
        assert!(page.contains("data-status-compensated=\"similar\""));
    }
}

#[tokio::test]
async fn version_names_the_commit_of_the_build() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (status, body) = send(&app, Method::GET, "/api/version", vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let version: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(version["name"], "data_storer");
    assert_eq!(version["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(version["commit"].as_str().unwrap().len(), 40);
    assert!(version["dirty"].is_boolean());
}
