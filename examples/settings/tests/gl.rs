//! The glow renderer against the reference: every screen state in both themes is drawn by both and compared, with
//! the limits the wgpu renderer has in `gpu.rs`, at every level of OpenGL. Needs EGL with a device (Mesa's llvmpipe is enough);
//! `ZELAZO_NO_GPU=1` says there is none.
#![cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]

use zelazo_example_settings::{STATES, WINDOW, state_harness};
use zelazo_gpu::gl::{GlFramePresenter, GlHeadless, GlLevel, GlSceneRenderer};
use zelazo_raster_cpu::{Frame, compare, diff_frame};
use zelazo_theme::Theme;

#[test]
fn every_screen_drawn_by_opengl_is_close_to_the_reference() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    for level in GlLevel::ALL {
        let context =
            GlHeadless::with_window(level, (1, 1)).expect("an EGL device, or ZELAZO_NO_GPU=1 where there is none");
        let gl = context.gl();
        let variants = [
            (Theme::dark(), 1.0),
            (Theme::light(), 1.0),
            (Theme::dark(), 1.5),
            (Theme::light(), 2.0),
        ];
        let mut presenter = GlFramePresenter::new(gl, level).unwrap();
        let mut renderer: Option<GlSceneRenderer> = None;
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/gl-compare");
        let (mut report, mut failed) = (Vec::new(), Vec::new());
        for (screen, state, _) in STATES {
            for (theme, scale) in variants.clone() {
                let name = format!("{screen}__{state}__{}__x{scale}__{level:?}", theme.name);
                let size = ((WINDOW.0 as f32 * scale) as u32, (WINDOW.1 as f32 * scale) as u32);
                let mut harness = state_harness(screen, state, theme, WINDOW).unwrap().unwrap();
                harness.set_scale(scale);
                harness.resize(size.0, size.1);
                let reference = harness.frame().unwrap().clone();
                let text = harness.text_engine();
                let (list, background, assets) = harness.paint_input().unwrap();
                let renderer = match &mut renderer {
                    Some(renderer) => renderer,
                    empty => empty.insert(GlSceneRenderer::new(gl, level, text).unwrap()),
                };
                let (canvas, _) = presenter.canvas(gl, size).unwrap();
                let stats = renderer.prepare(gl, list, assets, size, background);
                renderer.draw(gl, &canvas);
                let drawn = Frame::from_rgba(size.0, size.1, canvas.read_pixels(gl).unwrap()).unwrap();
                let (edges, close) = (
                    compare(&reference, &drawn, 24).unwrap(),
                    compare(&reference, &drawn, 4).unwrap(),
                );
                report.push(format!(
                    "{name}: {:.3}% over 24, {:.3}% over 4, max delta {}, {} instances",
                    edges.percent(),
                    close.percent(),
                    close.max_delta,
                    stats.instances
                ));
                if close.max_delta > 64 || edges.percent() > 0.1 || close.percent() > 1.0 {
                    drawn.save_png(&out.join(format!("{name}.gl.png"))).unwrap();
                    reference.save_png(&out.join(format!("{name}.cpu.png"))).unwrap();
                    diff_frame(&reference, &drawn, 4)
                        .unwrap()
                        .save_png(&out.join(format!("{name}.diff.png")))
                        .unwrap();
                    failed.push(name.clone());
                }
                assert_eq!(
                    stats.textures, 0,
                    "{name}: no picture, so draw calls part only where the class of quads changes"
                );
            }
        }
        assert!(
            failed.is_empty(),
            "{failed:?} differ too much from the reference, pictures in {}:\n{}",
            out.display(),
            report.join("\n")
        );
    }
}
