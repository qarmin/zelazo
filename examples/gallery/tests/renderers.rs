//! Every page drawn by every renderer: as the reference draws it, in parts, and moved (`zelazo_gpu::verify`).
//! Needs a graphics adapter and EGL (Mesa's llvmpipe is enough for both); `ZELAZO_NO_GPU=1` says there is none.

use std::path::Path;

use zelazo_example_gallery::{Msg, PAGES, still};
use zelazo_gpu::verify::{Backend, Check, Drawing, Offscreen, Verdict};
use zelazo_raster_cpu::Frame;
use zelazo_test::Harness;
use zelazo_theme::Theme;

const WINDOW: (u32, u32) = (860, 620);
const CHART_PAGE: usize = 3;

/// The GPU parts a polygon between triangles, and a pixel at a corner where several meet is drawn by one of them, which
/// knows only its own edges: a few pixels of a pie are up to half a pixel's coverage off.
fn within_limits(page: usize, verdict: &Verdict) -> bool {
    let corners_only = page == CHART_PAGE
        && verdict.check == Check::Reference
        && verdict.visible_percent <= 0.02
        && verdict.close_percent <= 0.15;
    verdict.passed() || corners_only
}

fn check_pages(backend: Backend) {
    if backend != Backend::Cpu && std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test_out/renderers");
    let mut offscreen: Option<Offscreen> = None;
    let mut failed = Vec::new();
    for (theme, scale) in [(Theme::dark(), 1.0), (Theme::light(), 1.5)] {
        for page in 0..PAGES.len() {
            let mut h = Harness::new(still()).size(WINDOW.0, WINDOW.1).theme(theme.clone());
            h.send(Msg::Page(page));
            h.set_scale(scale);
            let size = ((WINDOW.0 as f32 * scale) as u32, (WINDOW.1 as f32 * scale) as u32);
            h.resize(size.0, size.1);
            let reference: Frame = h.frame().expect("a frame").clone();
            let text = h.text_engine();
            let scene = h.saved_scene().expect("a scene");
            let renderer = offscreen.get_or_insert_with(|| {
                Offscreen::new(backend, text).expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none")
            });
            let drawing = Drawing {
                list: &scene.list,
                assets: &scene.assets,
                size,
                background: scene.background,
            };
            for check in Check::ALL {
                let verdict = renderer.check(*check, drawing, &reference).expect("a verdict");
                if !within_limits(page, &verdict) {
                    let stem = format!("page{page}-{}-x{scale}-{backend}-{check}", theme.name);
                    verdict
                        .expected
                        .save_png(&out.join(format!("{stem}-expected.png")))
                        .expect("written");
                    verdict
                        .drawn
                        .save_png(&out.join(format!("{stem}-drawn.png")))
                        .expect("written");
                    let difference = verdict.difference().expect("equal sizes");
                    difference
                        .save_png(&out.join(format!("{stem}-difference.png")))
                        .expect("written");
                    std::fs::write(out.join(format!("{stem}.json")), scene.to_json().expect("JSON")).expect("written");
                    failed.push(format!("{stem}: {verdict}"));
                }
            }
        }
    }
    assert!(
        failed.is_empty(),
        "pictures and scenes for `just replay` in {}:\n{}",
        out.display(),
        failed.join("\n")
    );
}

#[test]
fn the_reference_draws_every_page_the_same_in_parts_and_moved() {
    check_pages(Backend::Cpu);
}

#[test]
fn wgpu_draws_every_page_as_the_reference_and_the_same_in_parts_and_moved() {
    check_pages(Backend::Wgpu);
}

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[test]
fn opengl_draws_every_page_as_the_reference_and_the_same_in_parts_and_moved() {
    // One after another: only the last OpenGL context made on a thread is current.
    for backend in [Backend::Gles3, Backend::Gl, Backend::Gles2] {
        check_pages(backend);
    }
}
