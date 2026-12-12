use axum::http::{Method, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;

use super::{Part, get, png_with, send, upload, zip_bytes};

pub async fn send_snapshots(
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

pub async fn json_of(app: &axum::Router, uri: &str) -> Value {
    let (status, body) = send(app, Method::GET, uri, vec![]).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    serde_json::from_slice(&body).unwrap()
}

pub async fn text_of(app: &axum::Router, uri: &str) -> String {
    let response = get(app, uri).await;
    assert_eq!(response.status(), StatusCode::OK, "{uri}");
    String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

pub fn two_versions() -> (Vec<u8>, Vec<u8>) {
    (
        png_with(100, 100, &[]),
        png_with(100, 100, &[(10, 20, 40, 50, [250, 0, 0])]),
    )
}
