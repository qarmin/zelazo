//! The GPU renderer against the reference: every screen state in both themes is drawn by both and compared.
//! Needs a graphics adapter (lavapipe is enough); `ZELAZO_NO_GPU=1` says there is none.

use zelazo_example_settings::{STATES, WINDOW, state_harness};
use zelazo_gpu::{Gpu, OffscreenTarget, SceneRenderer, read_pixels, wgpu};
use zelazo_raster_cpu::{Frame, compare, diff_frame};
use zelazo_theme::Theme;

#[test]
fn every_screen_drawn_on_the_gpu_is_close_to_the_reference() {
    if std::env::var_os("ZELAZO_NO_GPU").is_some() {
        return;
    }
    let gpu = Gpu::shared_headless().expect("a graphics adapter, or ZELAZO_NO_GPU=1 where there is none");
    // The last two are the same layouts on displays with more pixels per unit: larger glyphs, wider borders.
    let variants = [
        (Theme::dark(), 1.0),
        (Theme::light(), 1.0),
        (Theme::dark(), 1.5),
        (Theme::light(), 2.0),
    ];
    let mut renderer: Option<SceneRenderer> = None;
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/gpu-compare");
    let (mut report, mut failed) = (Vec::new(), Vec::new());
    for (screen, state, _) in STATES {
        for (theme, scale) in variants.clone() {
            let name = format!("{screen}__{state}__{}__x{scale}", theme.name);
            let size = ((WINDOW.0 as f32 * scale) as u32, (WINDOW.1 as f32 * scale) as u32);
            let target = OffscreenTarget::new(&gpu.device, size.0, size.1);
            let mut harness = state_harness(screen, state, theme, WINDOW).unwrap().unwrap();
            harness.set_scale(scale);
            harness.resize(size.0, size.1);
            let reference = harness.frame().unwrap().clone();
            let text = harness.text_engine();
            let (list, background, assets) = harness.paint_input().unwrap();
            let renderer =
                renderer.get_or_insert_with(|| SceneRenderer::new(&gpu.device, OffscreenTarget::FORMAT, text));
            let stats = renderer.prepare(&gpu.device, &gpu.queue, list, assets, size, background);
            let mut encoder = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            renderer.draw(&mut encoder, &target.view);
            gpu.queue.submit([encoder.finish()]);
            let drawn =
                Frame::from_rgba(size.0, size.1, read_pixels(&gpu.device, &gpu.queue, &target).unwrap()).unwrap();
            // Glyphs stand on the same grid in both renderers and match within a level; the antialiased edges of shapes
            // drawn from distance fields differ a little, which the limits below allow.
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
                drawn.save_png(&out.join(format!("{name}.gpu.png"))).unwrap();
                reference.save_png(&out.join(format!("{name}.cpu.png"))).unwrap();
                diff_frame(&reference, &drawn, 4)
                    .unwrap()
                    .save_png(&out.join(format!("{name}.diff.png")))
                    .unwrap();
                failed.push(name.clone());
            }
            assert_eq!(stats.draw_calls, 1, "{name}");
        }
    }
    assert!(
        failed.is_empty(),
        "{failed:?} differ too much from the reference, pictures in {}:\n{}",
        out.display(),
        report.join("\n")
    );
}
