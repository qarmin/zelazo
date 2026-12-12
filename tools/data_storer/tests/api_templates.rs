mod common;

use axum::http::{Method, StatusCode};
use common::*;
#[tokio::test]
async fn image_comparison_template_computes_statistics_and_renders_the_page() {
    let (app, _storage, _dir) = test_app(10 << 20).await;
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
    let (app, _storage, _dir) = test_app(10 << 20).await;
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
    let (app, _storage, dir) = test_app(10 << 20).await;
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
    let (app, _storage, _dir) = test_app(10 << 20).await;
    let archive = zip_bytes(&[
        ("index.html", b"x"),
        ("data_storer.json", br#"{"tags": ["APP", "egui"]}"#),
    ]);
    let (_, first) = upload(&app, "app-egui-screens", &[Part::File("r.zip", &archive)]).await;
    upload(
        &app,
        "suite-storybook",
        &[Part::Text("tags", "suite, storybook"), Part::File("index.html", b"x")],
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
    let (app, _storage, _dir) = test_app(10 << 20).await;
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
