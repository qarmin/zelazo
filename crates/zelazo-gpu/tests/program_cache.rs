//! Programs kept on disk: compiled and written by the first renderer, loaded by the next, which draws the same. A test
//! binary of its own, as the cache is process-wide. Needs EGL with a device; `ZELAZO_NO_GPU=1` says there is none.
#![cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]

#[path = "gl/fixture.rs"]
#[expect(dead_code, reason = "the fixture of the glow tests, of which this one uses a part")]
mod fixture;

use std::time::SystemTime;

use fixture::{BACKGROUND, benches, fill};
use zelazo_gpu::gl::set_program_cache;
use zelazo_layout::Rect;
use zelazo_raster_cpu::compare;
use zelazo_scene::{DisplayList, NoAssets};
use zelazo_theme::Color;

fn files(directory: &std::path::Path) -> Vec<(std::path::PathBuf, SystemTime)> {
    let mut found: Vec<_> = std::fs::read_dir(directory).map_or_default(|entries| {
        entries
            .flatten()
            .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?.modified().ok()?)))
            .collect()
    });
    found.sort();
    found
}

#[test]
fn programs_are_compiled_once_and_then_loaded_from_the_cache_drawing_the_same() {
    let directory = std::env::temp_dir().join(format!("zelazo-program-cache-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&directory));
    set_program_cache(Some(directory.clone()));
    let list = DisplayList::from_iter(vec![
        fill(
            "square",
            Rect::new(10.0, 10.0, 100.0, 60.0),
            0.0,
            Color::rgb(200, 60, 40),
        ),
        fill(
            "round",
            Rect::new(30.0, 80.0, 120.0, 50.0),
            12.0,
            Color::rgb(40, 160, 220),
        ),
    ]);
    let first: Vec<_> = benches().map(|mut bench| bench.draw(&list, &NoAssets).0).collect();
    let written = files(&directory);
    let second: Vec<_> = benches().map(|mut bench| bench.draw(&list, &NoAssets).0).collect();
    let after = files(&directory);
    set_program_cache(None);
    drop(std::fs::remove_dir_all(&directory));
    // No level hands out program binaries here: nothing to test.
    if first.is_empty() || written.is_empty() {
        return;
    }
    assert_eq!(
        after, written,
        "the second renderers wrote nothing: they loaded every program"
    );
    for (one, other) in first.iter().zip(&second) {
        assert_eq!(compare(one, other, 0).expect("equal sizes").differing, 0);
        assert_ne!(one.pixel(20, 20), Some([BACKGROUND.r, BACKGROUND.g, BACKGROUND.b, 255]));
    }
}
