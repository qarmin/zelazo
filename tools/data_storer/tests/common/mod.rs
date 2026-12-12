#![allow(dead_code, reason = "each test crate uses a subset of the shared helpers")]

pub mod picture;
pub mod snapshot_helpers;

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

pub const BOUNDARY: &str = "XBOUNDARYX";

pub enum Part<'a> {
    Text(&'a str, &'a str),
    File(&'a str, &'a [u8]),
    Named(&'a str, &'a str, &'a [u8]),
}

pub fn multipart_body(parts: &[Part]) -> Vec<u8> {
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

pub fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub async fn test_app(max_upload_bytes: u64) -> (Router, Arc<Storage>, TempDir) {
    let dir = TempDir::new().unwrap();
    let storage = Arc::new(Storage::open(dir.path().to_path_buf()).await.unwrap());
    let state = AppState {
        storage: Arc::clone(&storage),
        max_upload_bytes,
    };
    (build_router(state), storage, dir)
}

pub async fn send(app: &Router, method: Method, uri: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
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

pub async fn upload(app: &Router, project: &str, parts: &[Part<'_>]) -> (StatusCode, serde_json::Value) {
    let (status, body) = send(
        app,
        Method::POST,
        &format!("/api/projects/{project}/uploads"),
        multipart_body(parts),
    )
    .await;
    (status, serde_json::from_slice(&body).unwrap())
}

pub async fn get(app: &Router, uri: &str) -> axum::response::Response {
    app.clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

pub fn png_with(width: u32, height: u32, changes: &[(u32, u32, u32, u32, [u8; 3])]) -> Vec<u8> {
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

pub fn content_type(response: &axum::response::Response) -> &str {
    response.headers()["content-type"].to_str().unwrap()
}

pub fn location(response: &axum::response::Response) -> &str {
    response.headers()["location"].to_str().unwrap()
}

pub fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    Picture::new(width, height, [200, 30, 30]).png()
}

pub fn comparison_manifest(items: &str) -> String {
    format!(
        r#"{{"template": {{"name": "image-comparison", "version": 1, "before_label": "v1", "after_label": "v2",
            "properties": [{{"name": "commit", "value": "3f2a91c", "href": "https://gitlab.example/commit/3f2a91c"}}], "links": [{{"label": "raw report", "href": "old/same.png"}}],
            "items": [{items}]}}}}"#
    )
}
