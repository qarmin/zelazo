#[path = "common/picture.rs"]
mod picture;

use std::io::{Cursor, Write};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use data_storer::app::{AppState, build_router};
use data_storer::storage::Storage;
use http_body_util::BodyExt;
use picture::Picture;
use tempfile::TempDir;
use tower::ServiceExt;

const BOUNDARY: &str = "XBOUNDARYX";

enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a [u8]),
    Named(&'a str, &'a str, &'a [u8]),
}

fn multipart_body(parts: &[Part]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        write!(body, "--{BOUNDARY}\r\n").unwrap();
        match part {
            Part::Text(name, value) => {
                write!(
                    body,
                    "Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
                .unwrap();
            }
            Part::File(file_name, content) => {
                write!(
                    body,
                    "Content-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\r\n"
                )
                .unwrap();
                body.extend_from_slice(content);
                body.extend_from_slice(b"\r\n");
            }
            Part::Named(name, file_name, content) => {
                write!(
                    body,
                    "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file_name}\"\r\n\r\n"
                )
                .unwrap();
                body.extend_from_slice(content);
                body.extend_from_slice(b"\r\n");
            }
        }
    }
    write!(body, "--{BOUNDARY}--\r\n").unwrap();
    body
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

async fn test_app(max_upload_bytes: u64) -> (Router, TempDir) {
    let dir = TempDir::new().unwrap();
    let storage = Storage::open(dir.path().to_path_buf()).await.unwrap();
    let state = AppState {
        storage: Arc::new(storage),
        max_upload_bytes,
    };
    (build_router(state), dir)
}

async fn send(app: &Router, method: Method, uri: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder().method(method).uri(uri);
    if !body.is_empty() {
        request = request.header("content-type", format!("multipart/form-data; boundary={BOUNDARY}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (
        status,
        response.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

async fn upload(app: &Router, project: &str, parts: &[Part<'_>]) -> (StatusCode, serde_json::Value) {
    let (status, body) = send(
        app,
        Method::POST,
        &format!("/api/projects/{project}/uploads"),
        multipart_body(parts),
    )
    .await;
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn zip_upload_is_listed_and_served() {
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;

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
    let (app, dir) = test_app(10 << 20).await;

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
    let (app, _dir) = test_app(10 << 20).await;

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
    let (app, _dir) = test_app(1024).await;

    let (status, _) = upload(&app, "p", &[Part::File("index.html", &[b'a'; 4096])]).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn zip_bomb_over_limit_is_rejected() {
    let (app, _dir) = test_app(100_000).await;
    let archive = zip_bytes(&[("index.html", &vec![b'a'; 1_000_000])]);
    assert!(archive.len() < 100_000);

    let (status, _) = upload(&app, "p", &[Part::File("r.zip", &archive)]).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn same_label_in_same_second_gets_distinct_ids() {
    let (app, _dir) = test_app(10 << 20).await;
    let parts = [Part::Text("title", "x"), Part::File("index.html", b"x")];

    let (_, first) = upload(&app, "p", &parts).await;
    let (_, second) = upload(&app, "p", &parts).await;

    assert_ne!(first["id"], second["id"]);
}

#[tokio::test]
async fn delete_upload_and_project() {
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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

async fn get(app: &Router, uri: &str) -> axum::response::Response {
    app.clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

fn content_type(response: &axum::response::Response) -> &str {
    response.headers()["content-type"].to_str().unwrap()
}

#[tokio::test]
async fn subdirectory_without_trailing_slash_redirects_inside_upload() {
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;

    let (status, _) = upload(&app, "p", &[Part::Text("keep", "0"), Part::File("index.html", b"x")]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn manifest_in_upload_describes_it_in_a_single_request() {
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;

    let response = get(&app, "/usage").await;

    assert_eq!(content_type(&response), "text/plain; charset=utf-8");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("data_storer.json"));
}

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    Picture::new(width, height, [200, 30, 30]).png()
}

async fn thumbnail_of(app: &Router, project: &str, id: &str) -> (String, Vec<u8>) {
    let response = get(app, &format!("/api/projects/{project}/uploads/{id}/thumbnail")).await;
    let content_type = content_type(&response).to_owned();
    (
        content_type,
        response.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[tokio::test]
async fn large_thumbnail_is_shrunk_and_original_stays_in_upload() {
    let (app, _dir) = test_app(10 << 20).await;
    let screenshot = png_bytes(1024, 1280);
    let archive = zip_bytes(&[
        ("index.html", b"x"),
        ("shots/a.png", &screenshot),
        ("data_storer.json", br#"{"thumbnail": "shots/a.png"}"#),
    ]);

    let (_, created) = upload(&app, "p", &[Part::File("r.zip", &archive)]).await;

    assert_eq!(
        created["thumbnail"],
        serde_json::json!({"source": "attached", "path": "thumbnail.webp"})
    );
    let (content_type, preview) = thumbnail_of(&app, "p", created["id"].as_str().unwrap()).await;
    assert_eq!(content_type, "image/webp");
    let preview = imagia::decode(&preview).unwrap();
    assert_eq!((preview.width(), preview.height()), (640, 800));
    let url = created["url"].as_str().unwrap();
    assert_eq!(
        send(&app, Method::GET, &format!("{url}shots/a.png"), vec![]).await.1,
        screenshot
    );
}

#[tokio::test]
async fn small_thumbnail_is_kept_as_is() {
    let (app, _dir) = test_app(10 << 20).await;
    let small = png_bytes(320, 200);

    let (_, created) = upload(
        &app,
        "p",
        &[
            Part::File("index.html", b"x"),
            Part::Named("thumbnail", "cover.png", &small),
        ],
    )
    .await;

    assert_eq!(
        created["thumbnail"],
        serde_json::json!({"source": "attached", "path": "thumbnail.png"})
    );
    assert_eq!(
        thumbnail_of(&app, "p", created["id"].as_str().unwrap()).await,
        ("image/png".to_owned(), small)
    );
}

#[tokio::test]
async fn large_attached_thumbnail_replaces_the_original_file() {
    let (app, dir) = test_app(10 << 20).await;

    let (_, created) = upload(
        &app,
        "p",
        &[
            Part::File("index.html", b"x"),
            Part::Named("thumbnail", "cover.png", &png_bytes(1600, 900)),
        ],
    )
    .await;

    let upload_dir = dir.path().join("p").join(created["id"].as_str().unwrap());
    assert!(upload_dir.join("thumbnail.webp").exists());
    assert!(!upload_dir.join("thumbnail.png").exists());
}

#[tokio::test]
async fn broken_thumbnail_does_not_fail_the_upload() {
    let (app, _dir) = test_app(10 << 20).await;

    let (status, created) = upload(
        &app,
        "p",
        &[
            Part::File("index.html", b"x"),
            Part::Named("thumbnail", "cover.png", b"not a png"),
        ],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        created["thumbnail"],
        serde_json::json!({"source": "attached", "path": "thumbnail.png"})
    );
}

#[tokio::test]
async fn project_page_is_paginated() {
    let (app, _dir) = test_app(10 << 20).await;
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

fn png_with(width: u32, height: u32, changes: &[(u32, u32, u32, u32, [u8; 3])]) -> Vec<u8> {
    let mut picture = Picture::new(width, height, [40, 40, 40]);
    for &(left, top, right, bottom, color) in changes {
        for y in top..bottom {
            for x in left..right {
                picture.put(x, y, color);
            }
        }
    }
    picture.png()
}

fn comparison_manifest(items: &str) -> String {
    format!(
        r#"{{"template": {{"name": "image-comparison", "version": 1, "before_label": "v1", "after_label": "v2",
            "properties": [{{"name": "commit", "value": "3f2a91c", "href": "https://gitlab.example/commit/3f2a91c"}}], "links": [{{"label": "raw report", "href": "old/same.png"}}],
            "items": [{items}]}}}}"#
    )
}

#[tokio::test]
async fn image_comparison_template_computes_statistics_and_renders_the_page() {
    let (app, _dir) = test_app(10 << 20).await;
    let base = png_with(100, 100, &[]);
    let big = png_with(100, 100, &[(10, 20, 30, 30, [250, 0, 0])]);
    let barely = png_with(100, 100, &[(0, 0, 100, 100, [43, 43, 43])]);
    let small_base = png_with(64, 64, &[]);
    let two_spots = png_with(64, 64, &[(2, 2, 6, 6, [0, 255, 0]), (50, 50, 54, 54, [0, 255, 0])]);
    let taller = png_with(100, 120, &[]);
    let manifest = comparison_manifest(
        r#"{"name": "same", "group": "home", "before": "old/same.png", "after": "new/same.png"},
           {"name": "barely", "group": "home", "before": "old/same.png", "after": "new/barely.png"},
           {"name": "big_change", "group": "settings", "tags": ["unstable"], "note": "flaky clock", "before": "old/same.png", "after": "new/big.png"},
           {"name": "two_spots", "group": "settings", "before": "old/small.png", "after": "new/two_spots.png"},
           {"name": "resized", "before": "old/same.png", "after": "new/taller.png"},
           {"name": "brand_new", "after": "new/big.png"},
           {"name": "gone", "before": "old/small.png"},
           {"name": "crashed", "group": "settings", "error": "render timed out after 15 s", "links": [{"label": "log", "href": "logs/crashed.txt"}]}"#,
    );
    let archive = zip_bytes(&[
        ("data_storer.json", manifest.as_bytes()),
        ("old/same.png", &base),
        ("old/small.png", &small_base),
        ("new/same.png", &base),
        ("new/barely.png", &barely),
        ("new/big.png", &big),
        ("new/two_spots.png", &two_spots),
        ("new/taller.png", &taller),
    ]);

    let (status, created) = upload(
        &app,
        "screens",
        &[Part::Text("mode", "single"), Part::File("r.zip", &archive)],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["title"], "v1 -> v2");
    assert_eq!(
        created["summary"],
        "2 changed (max 2.00%), 1 resized, 1 added, 1 removed, 1 failed of 8 images"
    );
    assert_eq!(
        created["thumbnail"],
        serde_json::json!({"source": "in_upload", "path": "new/big.png"})
    );

    let (status, page) = send(&app, Method::GET, "/p/screens/", vec![]).await;
    let page = String::from_utf8(page).unwrap();
    assert_eq!(status, StatusCode::OK);
    let big_at = page.find("data-name=\"big_change").unwrap();
    let spots_at = page.find("data-name=\"two_spots").unwrap();
    assert!(
        big_at < spots_at,
        "changed images are sorted by share, most changed first"
    );
    for expected in [
        "2.00%",
        "200 px",
        "<a href=\"https://gitlab.example/commit/3f2a91c\">3f2a91c</a>",
        "20x10</b> at 10,20",
        "2</b> regions",
        "1</b> region<",
        "100x100</b> -&gt; <b>100x120",
        "flaky clock",
        "3f2a91c",
        "data-tag-toggle=\"unstable\"",
        "class=\"chip toggle status identical\" data-status-toggle=\"identical\"",
        "identical <span class=\"counter\">2</span>",
        "class=\"chip toggle status changed on\"",
        "class=\"chip toggle tag on\"",
        "data-src=\"new/big.png\"",
        "href=\"?files\"",
        "render timed out after 15 s",
        "href=\"logs/crashed.txt\"",
        "data-group-check=\"settings\"",
        "data-status-toggle=\"failed\"",
        "class=\"advanced\"",
        "data-share=\"0.02\"",
        "v1<span class=\"arrow\"> -&gt; </span>v2",
        "<b>1</b> added",
        "<b>1</b> removed",
        "With changes",
        "most changed first",
        "<h2>Added<span class=\"muted\"> - v2</span></h2>",
    ] {
        assert!(page.contains(expected), "{expected} missing");
    }
    assert!(
        !page.contains("href=\"new/") && !page.contains(" src=\"new/"),
        "images are neither links nor loaded up front"
    );
    let (_, files) = send(&app, Method::GET, "/p/screens/?files", vec![]).await;
    assert!(String::from_utf8(files).unwrap().contains("href=\"old/\""));
}

#[expect(
    clippy::string_slice,
    reason = "the indices come from `find` on ASCII markers, so they are char boundaries"
)]
fn visible_text(page: &str) -> String {
    let mut text = String::new();
    let mut rest = page;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        let closing = ["script", "style"]
            .into_iter()
            .find(|tag| rest.starts_with(&format!("<{tag}")))
            .map(|tag| format!("</{tag}>"));
        let end = match closing {
            Some(closing) => rest.find(&closing).map(|at| at + closing.len()),
            None => rest.find('>').map(|at| at + 1),
        };
        rest = &rest[end.unwrap_or(rest.len())..];
        text.push(' ');
    }
    text.push_str(rest);
    let titles = page
        .split(" title=\"")
        .skip(1)
        .filter_map(|tail| tail.split('"').next());
    for title in titles {
        text.push(' ');
        text.push_str(title);
    }
    text
}

#[tokio::test]
async fn peer_comparison_names_differences_and_sides_instead_of_changes() {
    let (app, _dir) = test_app(10 << 20).await;
    let base = png_with(100, 100, &[]);
    let big = png_with(100, 100, &[(10, 20, 30, 30, [250, 0, 0])]);
    let taller = png_with(100, 120, &[]);
    let manifest = comparison_manifest(
        r#"{"name": "same", "group": "home", "before": "a/same.png", "after": "b/same.png"},
           {"name": "big_change", "group": "home", "before": "a/same.png", "after": "b/big.png"},
           {"name": "taller", "group": "home", "before": "a/same.png", "after": "b/taller.png"},
           {"name": "egui_only", "group": "home", "after": "b/big.png"},
           {"name": "svelte_only", "group": "home", "before": "a/same.png"}"#,
    )
    .replace(r#""version": 1,"#, r#""version": 1, "comparison": "peers","#)
    .replace(
        r#""before_label": "v1", "after_label": "v2""#,
        r#""before_label": "svelte", "after_label": "egui""#,
    );
    let archive = zip_bytes(&[
        ("data_storer.json", manifest.as_bytes()),
        ("a/same.png", &base),
        ("b/same.png", &base),
        ("b/big.png", &big),
        ("b/taller.png", &taller),
    ]);

    let (status, created) = upload(
        &app,
        "peers",
        &[Part::Text("mode", "single"), Part::File("r.zip", &archive)],
    )
    .await;

    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["title"], "svelte vs egui");
    assert_eq!(
        created["summary"],
        "2 different (max 2.00%), 1 only in egui, 1 only in svelte of 5 images"
    );
    let (_, page) = send(&app, Method::GET, "/p/peers/", vec![]).await;
    let page = String::from_utf8(page).unwrap();
    for expected in [
        "svelte<span class=\"arrow\"> vs </span>egui",
        "<b>2</b> different",
        "<b>1</b> only in egui",
        "<b>1</b> only in svelte",
        "<h2>Different</h2>",
        "<h2>Different size</h2>",
        "<h2>Only in egui</h2>",
        "<h2>Only in svelte</h2>",
        "class=\"tag resized\">different size<",
        "class=\"tag added\">only in egui<",
        "data-status-toggle=\"added\" title=\"show or hide the images only in egui\">only in egui ",
        "title=\"show or hide the different images\">different ",
        "egui:1",
        "svelte:1",
        "With differences",
        "most different first",
        "svelte <b>100x100</b>",
        "data-status=\"changed\" data-tags=\"\" data-group=\"home\" data-share=\"1\" data-label=\"taller\"",
    ] {
        assert!(page.contains(expected), "{expected} missing");
    }
    assert!(!page.contains("data-status-toggle=\"resized\""));
    let text = visible_text(&page);
    for unexpected in [
        "added",
        "removed",
        "resized",
        "Added",
        "Removed",
        "Resized",
        "With changes",
        "most changed",
        " -> ",
    ] {
        assert!(!text.contains(unexpected), "{unexpected} shown in a peer comparison");
    }
}

#[tokio::test]
async fn outdated_template_results_are_computed_again_when_viewed() {
    let (app, dir) = test_app(10 << 20).await;
    let picture = png_with(8, 8, &[]);
    let changed = png_with(8, 8, &[(0, 0, 2, 2, [255, 0, 0])]);
    let manifest = comparison_manifest(r#"{"name": "a", "before": "a.png", "after": "b.png"}"#);
    let archive = zip_bytes(&[
        ("data_storer.json", manifest.as_bytes()),
        ("a.png", &picture),
        ("b.png", &changed),
    ]);
    let (_, created) = upload(
        &app,
        "p",
        &[Part::Text("mode", "single"), Part::File("r.zip", &archive)],
    )
    .await;
    let results = dir
        .path()
        .join("p")
        .join(created["id"].as_str().unwrap())
        .join("template_results.json");
    std::fs::write(&results, r#"{"outcomes": []}"#).unwrap();

    let (status, page) = send(&app, Method::GET, "/p/p/", vec![]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(page).unwrap().contains("6.25%"));
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&results).unwrap()).unwrap();
    assert_eq!(stored["format"], 2);
    assert_eq!(stored["outcomes"][0]["status"], "changed");
}

#[tokio::test]
async fn upload_tags_are_shown_and_filterable_on_the_project_list() {
    let (app, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("index.html", b"x"),
        ("data_storer.json", br#"{"tags": ["APP", "egui"]}"#),
    ]);
    let (_, first) = upload(&app, "app-egui-screens", &[Part::File("r.zip", &archive)]).await;
    upload(
        &app,
        "suite-storybook",
        &[
            Part::Text("tags", "suite, storybook"),
            Part::File("index.html", b"x"),
        ],
    )
    .await;
    let (status, _) = upload(
        &app,
        "p",
        &[Part::Text("tags", "two words!"), Part::File("index.html", b"x")],
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(first["tags"], serde_json::json!(["app", "egui"]));
    let (_, home) = send(&app, Method::GET, "/", vec![]).await;
    let home = String::from_utf8(home).unwrap();
    for expected in [
        "data-tag-choice=\"app\"",
        "data-tag-choice=\"storybook\"",
        "data-tags=\"app egui\"",
        "data-tags=\"storybook suite\"",
    ] {
        assert!(home.contains(expected), "{expected} missing");
    }
    let (_, projects) = send(&app, Method::GET, "/api/projects", vec![]).await;
    let projects: serde_json::Value = serde_json::from_slice(&projects).unwrap();
    assert!(
        projects
            .as_array()
            .unwrap()
            .iter()
            .any(|project| project["tags"] == serde_json::json!(["app", "egui"]))
    );
}

#[tokio::test]
async fn invalid_template_is_rejected() {
    let (app, _dir) = test_app(10 << 20).await;
    let picture = png_with(8, 8, &[]);
    let one_item = r#"{"name": "a", "before": "a.png", "after": "a.png"}"#;
    let cases = [
        (
            r#"{"template": {"name": "image-comparison", "version": 2, "items": []}}"#.to_owned(),
            false,
            "version 2",
        ),
        (
            r#"{"template": {"name": "chart", "version": 1}}"#.to_owned(),
            false,
            "unknown template",
        ),
        (
            comparison_manifest(r#"{"name": "a", "after": "missing.png"}"#),
            false,
            "not a file",
        ),
        (
            comparison_manifest(&format!("{one_item}, {one_item}")),
            false,
            "not unique",
        ),
        (
            comparison_manifest(r#"{"name": "a", "tags": ["two words"], "after": "a.png"}"#),
            false,
            "tag",
        ),
        (comparison_manifest(r#"{"name": "a"}"#), false, "needs"),
        (
            comparison_manifest(one_item).replace(r#""version": 1,"#, r#""version": 1, "comparison": "rivals","#),
            false,
            "unknown variant",
        ),
        (
            comparison_manifest(one_item).replace("old/same.png", "javascript:alert(1)"),
            false,
            "link",
        ),
        (comparison_manifest(one_item), true, "index.html"),
    ];
    for (manifest, with_index, expected) in cases {
        let mut entries = vec![("data_storer.json", manifest.as_bytes()), ("a.png", &picture[..])];
        if with_index {
            entries.push(("index.html", b"x"));
        }
        let (status, body) = upload(
            &app,
            "p",
            &[Part::Text("mode", "single"), Part::File("r.zip", &zip_bytes(&entries))],
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{expected}: {body}");
        assert!(body["error"].as_str().unwrap().contains(expected), "{expected}: {body}");
    }
}

fn location(response: &axum::response::Response) -> &str {
    response.headers()["location"].to_str().unwrap()
}

#[tokio::test]
async fn single_project_is_served_at_a_stable_address_and_replaced_by_every_upload() {
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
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
    let (app, _dir) = test_app(10 << 20).await;
    let (status, body) = send(&app, Method::GET, "/api/version", vec![]).await;
    assert_eq!(status, StatusCode::OK);
    let version: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(version["name"], "data_storer");
    assert_eq!(version["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(version["commit"].as_str().unwrap().len(), 40);
    assert!(version["dirty"].is_boolean());
}
