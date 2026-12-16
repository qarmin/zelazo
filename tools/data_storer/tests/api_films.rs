mod common;

use axum::http::{Method, StatusCode};
use common::*;

const MANIFEST: &str = r#"{
    "template": {"name": "films", "version": 1, "films": [
        {"script": "button_states", "variant": "v1_dim", "file": "button_states/v1_dim.mp4"},
        {"script": "button_states", "variant": "v2_bright", "file": "button_states/v2_bright.mp4", "note": "second try"},
        {"script": "spinner", "file": "spinner/spinner.mp4"}
    ]}
}"#;

#[tokio::test]
async fn films_are_listed_by_script_and_played_one_by_one_without_any_comparison() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("data_storer.json", MANIFEST.as_bytes()),
        ("button_states/v1_dim.mp4", b"film one"),
        ("button_states/v2_bright.mp4", b"film two"),
        ("spinner/spinner.mp4", b"film three"),
    ]);
    let (status, created) = upload(
        &app,
        "films",
        &[Part::Text("mode", "single"), Part::File("f.zip", &archive)],
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["summary"], "3 films of 2 scripts");

    let (status, page) = send(&app, Method::GET, "/p/films/", vec![]).await;
    let page = String::from_utf8(page).unwrap();
    assert_eq!(status, StatusCode::OK);
    for expected in [
        "<h2>button_states</h2>",
        "<h2>spinner</h2>",
        "src=\"button_states/v2_bright.mp4\"",
        "v1_dim",
        "second try",
        "<video controls",
    ] {
        assert!(page.contains(expected), "{expected} missing in {page}");
    }
    let (status, video) = send(&app, Method::GET, "/p/films/button_states/v1_dim.mp4", vec![]).await;
    assert_eq!((status, video.as_slice()), (StatusCode::OK, b"film one".as_slice()));
}

#[tokio::test]
async fn an_upload_naming_a_film_that_is_not_in_it_is_refused() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("data_storer.json", MANIFEST.as_bytes()),
        ("spinner/spinner.mp4", b"film"),
    ]);
    let (status, body) = upload(&app, "films", &[Part::File("f.zip", &archive)]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}
