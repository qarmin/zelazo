mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use common::*;
use http_body_util::BodyExt;
use tower::ServiceExt;
#[tokio::test]
async fn zip_upload_is_listed_and_served() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[("index.html", b"<h1>hi</h1>"), ("shots/a.png", b"png")]);

    let (status, created) = upload(
        &app,
        "acme-ui",
        &[Part::Text("title", "abc-vs-def"), Part::File("r.zip", &archive)],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    let url = created["url"].as_str().unwrap().to_owned();
    assert!(created["id"].as_str().unwrap().ends_with("-abc-vs-def"));
    assert_eq!(
        send(&app, Method::GET, &url, vec![]).await,
        (StatusCode::OK, b"<h1>hi</h1>".to_vec())
    );
    assert_eq!(
        send(&app, Method::GET, &format!("{url}shots/a.png"), vec![]).await.1,
        b"png"
    );
    let (_, listing) = send(&app, Method::GET, "/api/projects/acme-ui/uploads", vec![]).await;
    let listing: serde_json::Value = serde_json::from_slice(&listing).unwrap();
    assert_eq!(listing[0]["title"], "abc-vs-def");
    assert_eq!(listing[0]["size_bytes"], 14);
}

#[tokio::test]
async fn plain_files_keep_relative_paths() {
    let (app, _storage, _dir) = test_app(10 << 20).await;

    let (status, created) = upload(
        &app,
        "p",
        &[Part::File("index.html", b"x"), Part::File("img/b.png", b"bb")],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    let url = created["url"].as_str().unwrap();
    assert_eq!(
        send(&app, Method::GET, &format!("{url}img/b.png"), vec![]).await.1,
        b"bb"
    );
}

#[tokio::test]
async fn upload_without_files_is_rejected_and_leaves_nothing() {
    let (app, _storage, dir) = test_app(10 << 20).await;

    let (status, _) = upload(&app, "p", &[Part::Text("title", "empty")]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        send(&app, Method::GET, "/api/projects/p/uploads", vec![]).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(std::fs::read_dir(dir.path().join(".staging")).unwrap().count(), 0);
}

#[tokio::test]
async fn path_traversal_is_rejected() {
    let (app, _storage, _dir) = test_app(10 << 20).await;

    let (status, _) = upload(
        &app,
        "p",
        &[Part::File("../evil.html", b"x"), Part::File("index.html", b"x")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = upload(&app, "..", &[Part::File("index.html", b"x")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn upload_over_limit_is_rejected() {
    let (app, _storage, _dir) = test_app(1024).await;

    let (status, _) = upload(&app, "p", &[Part::File("index.html", &[b'a'; 4096])]).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn zip_bomb_over_limit_is_rejected() {
    let (app, _storage, _dir) = test_app(100_000).await;
    let archive = zip_bytes(&[("index.html", &vec![b'a'; 1_000_000])]);
    assert!(archive.len() < 100_000);

    let (status, _) = upload(&app, "p", &[Part::File("r.zip", &archive)]).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn same_label_in_same_second_gets_distinct_ids() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let parts = [Part::Text("title", "x"), Part::File("index.html", b"x")];

    let (_, first) = upload(&app, "p", &parts).await;
    let (_, second) = upload(&app, "p", &parts).await;

    assert_ne!(first["id"], second["id"]);
}

#[tokio::test]
async fn delete_upload_and_project() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (_, first) = upload(&app, "p", &[Part::File("index.html", b"1")]).await;
    let (_, second) = upload(
        &app,
        "p",
        &[Part::Text("title", "second"), Part::File("index.html", b"2")],
    )
    .await;

    let first_url = first["url"].as_str().unwrap();
    let first_id = first["id"].as_str().unwrap();
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("/api/projects/p/uploads/{first_id}"),
        vec![],
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        send(&app, Method::GET, first_url, vec![]).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, Method::GET, second["url"].as_str().unwrap(), vec![]).await.0,
        StatusCode::OK
    );

    assert_eq!(
        send(&app, Method::DELETE, "/api/projects/p", vec![]).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&app, Method::DELETE, "/api/projects/p", vec![]).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn pages_render_projects_and_escape_labels() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    upload(
        &app,
        "proj",
        &[
            Part::Text("title", "<script>x</script>"),
            Part::File("index.html", b"x"),
        ],
    )
    .await;

    let (status, home) = send(&app, Method::GET, "/", vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let home = String::from_utf8(home).unwrap();
    assert!(home.contains("href=\"/p/proj\""));
    assert!(home.contains("class=\"card-delete\"") && home.contains("data-delete=\"/api/projects/proj\""));
    let (status, project) = send(&app, Method::GET, "/projects/proj", vec![]).await;
    let project = String::from_utf8(project).unwrap();
    assert_eq!(status, StatusCode::OK);
    assert!(project.contains("/p/proj/"));
    assert!(project.contains("&lt;script&gt;x&lt;/script&gt;"));
}

#[tokio::test]
async fn upload_root_without_trailing_slash_redirects() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (_, created) = upload(&app, "p", &[Part::File("index.html", b"x")]).await;
    let id = created["id"].as_str().unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/p/p/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
}

#[tokio::test]
async fn subdirectory_without_trailing_slash_redirects_inside_upload() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[("index.html", b"root"), ("ui/index.html", b"ui")]);
    let (_, created) = upload(&app, "p", &[Part::File("sb.zip", &archive)]).await;
    let url = created["url"].as_str().unwrap();

    let response = get(&app, &format!("{url}ui")).await;

    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()["location"], format!("{url}ui/"));
    assert_eq!(send(&app, Method::GET, &format!("{url}ui/"), vec![]).await.1, b"ui");
}

#[tokio::test]
async fn zip_with_single_top_directory_is_served_from_its_contents() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("storybook/index.html", b"catalogue"),
        ("storybook/ui/index.json", b"{}"),
    ]);

    let (status, created) = upload(&app, "p", &[Part::File("sb.zip", &archive)]).await;

    assert_eq!(status, StatusCode::CREATED);
    let url = created["url"].as_str().unwrap();
    assert_eq!(send(&app, Method::GET, url, vec![]).await.1, b"catalogue");
    assert_eq!(
        send(&app, Method::GET, &format!("{url}ui/index.json"), vec![]).await.1,
        b"{}"
    );
}

#[tokio::test]
async fn directory_without_index_html_is_listed_and_text_is_shown_inline() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("hal/app/main.py", b"-old\n+new\n"),
        ("report.md", b"# report"),
        ("README", b"plain"),
        ("blob", &[0, 1, 2]),
        ("a b%.png", b"png"),
    ]);
    let (_, created) = upload(&app, "diffs", &[Part::File("d.zip", &archive)]).await;
    let url = created["url"].as_str().unwrap();

    let root = get(&app, url).await;
    assert_eq!(root.status(), StatusCode::OK);
    let listing = String::from_utf8(root.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(listing.contains(r#"href="hal/""#));
    assert!(listing.contains(r#"href="a%20b%25.png""#));
    assert!(!listing.contains(r#"href="../""#));
    let nested = get(&app, &format!("{url}hal/app/")).await;
    let nested = String::from_utf8(nested.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(nested.contains(r#"href="main.py""#) && nested.contains(r#"href="../""#));

    for file in ["hal/app/main.py", "report.md", "README"] {
        let response = get(&app, &format!("{url}{file}")).await;
        assert_eq!(content_type(&response), "text/plain; charset=utf-8", "{file}");
    }
    assert_eq!(
        content_type(&get(&app, &format!("{url}blob")).await),
        "application/octet-stream"
    );
    assert_eq!(
        content_type(&get(&app, &format!("{url}a%20b%25.png")).await),
        "image/png"
    );
}

#[tokio::test]
async fn latest_alias_and_keep_hold_a_single_instance() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let (_, first) = upload(&app, "storybook", &[Part::File("index.html", b"1")]).await;
    let (status, second) = upload(
        &app,
        "storybook",
        &[Part::Text("keep", "1"), Part::File("index.html", b"2")],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(second["pruned"], serde_json::json!([first["id"]]));
    assert_eq!(send(&app, Method::GET, "/p/storybook/latest/", vec![]).await.1, b"2");
    assert_eq!(
        get(&app, "/p/storybook/latest").await.headers()["location"],
        "/p/storybook/latest/"
    );
    let (_, listing) = send(&app, Method::GET, "/api/projects/storybook/uploads", vec![]).await;
    let listing: serde_json::Value = serde_json::from_slice(&listing).unwrap();
    assert_eq!(listing.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn invalid_keep_is_rejected() {
    let (app, _storage, _dir) = test_app(10 << 20).await;

    let (status, _) = upload(&app, "p", &[Part::Text("keep", "0"), Part::File("index.html", b"x")]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn manifest_in_upload_describes_it_in_a_single_request() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let manifest = br#"{"title": "fix-x -> develop (21-06-2026)", "summary": "10% diff (2/3 screens)", "thumbnail": "report/changed/1.png", "keep": 1}"#;
    let archive = zip_bytes(&[
        ("report/index.html", b"report"),
        ("report/changed/1.png", b"shot"),
        ("report/data_storer.json", manifest),
    ]);
    upload(&app, "app-gui", &[Part::File("old.html", b"old")]).await;

    let (status, created) = upload(&app, "app-gui", &[Part::File("r.zip", &archive)]).await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["title"], "fix-x -> develop (21-06-2026)");
    assert_eq!(created["summary"], "10% diff (2/3 screens)");
    assert_eq!(
        created["thumbnail"],
        serde_json::json!({"source": "in_upload", "path": "changed/1.png"})
    );
    assert!(created["id"].as_str().unwrap().ends_with("-fix-x-develop-21-06-2026"));
    assert_eq!(created["pruned"].as_array().unwrap().len(), 1);
    let thumbnail = get(&app, "/api/projects/app-gui/uploads/latest/thumbnail").await;
    assert_eq!(content_type(&thumbnail), "image/png");

    let (_, home) = send(&app, Method::GET, "/", vec![]).await;
    let home = String::from_utf8(home).unwrap();
    assert!(home.contains("10% diff (2/3 screens)"));
    assert!(home.contains(&format!(
        "/api/projects/app-gui/uploads/{}/thumbnail",
        created["id"].as_str().unwrap()
    )));
}

#[tokio::test]
async fn form_fields_override_manifest_and_attached_thumbnail_is_served() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("index.html", b"x"),
        ("data_storer.json", br#"{"title": "from file", "summary": "kept"}"#),
    ]);

    let (status, created) = upload(
        &app,
        "p",
        &[
            Part::Text("title", "from form"),
            Part::File("r.zip", &archive),
            Part::Named("thumbnail", "cover.PNG", b"img"),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["title"], "from form");
    assert_eq!(created["summary"], "kept");
    let id = created["id"].as_str().unwrap();
    assert_eq!(
        send(
            &app,
            Method::GET,
            &format!("/api/projects/p/uploads/{id}/thumbnail"),
            vec![]
        )
        .await
        .1,
        b"img"
    );
}

#[tokio::test]
async fn invalid_manifest_or_thumbnail_is_rejected() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    for (manifest, files) in [
        (&br#"{"titel": "typo"}"#[..], &[][..]),
        (br#"{"thumbnail": "missing.png"}"#, &[][..]),
        (br#"{"thumbnail": "notes.txt"}"#, &[("notes.txt", &b"x"[..])][..]),
    ] {
        let mut entries = vec![("index.html", &b"x"[..]), ("data_storer.json", manifest)];
        entries.extend_from_slice(files);
        let (status, body) = upload(&app, "p", &[Part::File("r.zip", &zip_bytes(&entries))]).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn usage_serves_the_readme_as_text() {
    let (app, _storage, _dir) = test_app(10 << 20).await;

    let response = get(&app, "/usage").await;

    assert_eq!(content_type(&response), "text/plain; charset=utf-8");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("data_storer.json"));
}

#[tokio::test]
async fn project_page_is_paginated() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    for index in 0..51 {
        let title = format!("tag-{index:03}");
        upload(
            &app,
            "p",
            &[Part::Text("title", &title), Part::File("index.html", b"x")],
        )
        .await;
    }
    let page = |query: &'static str| {
        let app = app.clone();
        async move { String::from_utf8(send(&app, Method::GET, &format!("/projects/p{query}"), vec![]).await.1).unwrap() }
    };

    let first = page("").await;
    assert!(first.contains("Page 1 of 2") && first.contains("tag-050") && !first.contains("tag-000"));
    assert_eq!(first.matches("class=\"title\"").count(), 50);
    let second = page("?page=2").await;
    assert!(second.contains("tag-000") && !second.contains("tag-001") && !second.contains("class=\"badge\""));
    assert!(page("?page=99").await.contains("Page 2 of 2"));
}
