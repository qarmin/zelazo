mod common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use common::*;
use http_body_util::BodyExt;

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
    let (app, _storage, _dir) = test_app(10 << 20).await;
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
    let (app, _storage, _dir) = test_app(10 << 20).await;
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
    let (app, _storage, dir) = test_app(10 << 20).await;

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
    let (app, _storage, _dir) = test_app(10 << 20).await;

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
