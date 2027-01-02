use zelazo_gpu::{
    GpuError, PixelRect,
    gl::{GlFramePresenter, GlLevel, GlSceneRenderer, GlTarget},
};
use zelazo_ir::{LineCap, MediaFit};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, compare};
use zelazo_scene::{Command, Damage, DisplayList, MemoryAssets, NoAssets, Op, diff};
use zelazo_text::SharedText;
use zelazo_theme::Color;
use zelazo_video::{ColorMatrix, PixelFormat, byte_len};

use crate::*;

#[test]
fn yuv_frames_converted_by_opengl_match_the_cpu_conversion() {
    for mut bench in benches() {
        let video = |rect, source: &str, fit| {
            let op = Op::Video {
                rect,
                source: source.to_owned(),
                fit,
                tint: Color::white(),
                sampling: zelazo_ir::Sampling::Linear,
            };
            at(source, None, op)
        };
        let list = DisplayList::from_iter(vec![
            video(Rect::new(4.0, 4.0, 63.0, 47.0), "odd", MediaFit::Fill),
            video(Rect::new(80.0, 4.0, 64.0, 48.0), "nv12", MediaFit::Fill),
            video(Rect::new(4.0, 60.0, 64.0, 48.0), "hd", MediaFit::Fill),
            video(Rect::new(150.0, 60.0, 80.0, 90.0), "nv12", MediaFit::Cover),
        ]);
        let assets = |shift| {
            MemoryAssets::default()
                .with_video("odd", i420(63, 47, 0))
                .with_video("nv12", nv12(64, 48, shift))
                .with_video("hd", i420(64, 48, 9).with_matrix(ColorMatrix::Bt709Limited))
        };
        let (result, stats) = bench.against(&list, &assets(5), 2);
        assert!(result.percent() < 0.5 && result.max_delta <= 8, "{result:?}");
        assert_eq!((stats.textures, stats.texture_uploads, stats.missing_media), (3, 3, 0));
        // The planes go up as they are at every level: a pass of the renderer converts them.
        let planes = byte_len(PixelFormat::I420, 63, 47) + 2 * byte_len(PixelFormat::I420, 64, 48);
        assert_eq!(stats.texture_bytes, planes, "{:?}", bench.level());

        // At its own size on whole pixels nothing is filtered: the conversion alone, within a level.
        let own = DisplayList::from_iter(list.commands.iter().take(3).map(|command| Command::clone(command)));
        let (result, _) = bench.against(&own, &assets(77), 1);
        assert!(result.is_identical(), "{result:?}");
    }
}

#[test]
fn strided_frames_of_every_format_and_matrix_converted_by_opengl_match_the_cpu_conversion() {
    let (commands, assets) = strided::every_format();
    let list = DisplayList::from_iter(commands);
    let planes: usize = strided::FORMATS
        .iter()
        .map(|&format| strided::MATRICES.len() * byte_len(format, strided::TILE.0, strided::TILE.1))
        .sum();
    for mut bench in benches() {
        let (result, stats) = bench.against(&list, &assets, 1);
        assert!(result.is_identical(), "{:?}: {result:?}", bench.level());
        assert_eq!(stats.texture_bytes, planes, "{:?}", bench.level());
    }
}

#[test]
fn repainting_only_the_damaged_regions_gives_the_frame_a_full_draw_gives() {
    for mut bench in benches() {
        let assets = MemoryAssets::default().with("photo", picture(40, 30, 0, true));
        let scene = |x: f32, hovered: bool| {
            let button = if hovered {
                Color::rgb(90, 120, 250)
            } else {
                Color::rgb(60, 80, 200)
            };
            DisplayList::from_iter(vec![
                fill("card", Rect::new(20.0, 20.0, 120.0, 60.0), 8.0, Color::rgb(40, 44, 52)),
                fill("button", Rect::new(30.0, 30.0, 60.0, 24.0), 6.0, button),
                image(Rect::new(x, 100.0, 40.0, 30.0), "photo", None),
                line("mark", vec![[150.0, 20.0], [230.0, 70.0]], 2.0, LineCap::Round, None),
            ])
        };
        let (before, after) = (scene(150.0, false), scene(160.5, true));
        let (whole, _) = {
            bench.draw(&before, &assets);
            bench.draw(&after, &assets)
        };
        bench.draw(&before, &assets);
        let Damage::Regions(regions) = diff(&before, &after).damage else {
            panic!("a small change is a few regions");
        };
        let regions: Vec<PixelRect> = regions
            .iter()
            .filter_map(|rect| PixelRect::covering(rect.x, rect.y, rect.width, rect.height, SIZE))
            .map(|region| region.grown(SIZE))
            .collect();
        assert!(!regions.is_empty());
        let canvas = bench.canvas();
        let gl = bench.context.gl();
        let stats = bench.renderer.prepare(gl, &after, &assets, SIZE, BACKGROUND);
        bench.renderer.draw_regions(gl, &canvas, &regions);
        // Four vertices of 104 bytes per quad where OpenGL cannot draw instances of 96.
        let quad = if bench.level() == GlLevel::Gles2 { 4 * 104 } else { 96 };
        assert!(
            stats.instance_bytes > 0 && stats.instance_bytes < 4 * quad,
            "only the changed quads: {stats:?}"
        );
        let partial = bench.read();
        let result = compare(&whole, &partial, 0).expect("equal sizes");
        assert!(result.is_identical(), "{result:?}");
    }
}

#[test]
fn a_frame_larger_than_a_texture_is_refused_and_the_next_smaller_one_drawn() {
    for level in levels() {
        let context = context(level);
        let gl = context.gl();
        let mut presenter = GlFramePresenter::new(gl, level).unwrap();
        let refused = presenter.canvas(gl, (1 << 20, 16)).err();
        assert!(matches!(refused, Some(GpuError::TooLarge { .. })), "{refused:?}");
        presenter.canvas(gl, SIZE).unwrap();
        assert!(context.check_reset().is_ok(), "nothing was reset");
    }
}

#[test]
fn a_cpu_frame_is_uploaded_by_regions_and_reaches_the_window_the_right_way_up() {
    for level in levels() {
        let context = context(level);
        let gl = context.gl();
        let mut presenter = GlFramePresenter::new(gl, level).unwrap();
        assert_eq!(presenter.read_pixels(gl).unwrap(), None, "no frame yet");
        let (before, after) = (pattern(7), pattern(99));
        let stats = presenter.upload(gl, SIZE, &before, None).unwrap();
        assert!(stats.reallocated);
        assert_eq!((stats.regions, stats.bytes), (1, before.len()));
        assert_eq!(presenter.read_pixels(gl).unwrap(), Some((SIZE, before.clone())));
        let canvas = presenter.canvas(gl, SIZE).unwrap().0;
        assert_eq!(canvas.read_pixels(gl).unwrap(), before);

        let region = PixelRect {
            x: 10,
            y: 5,
            width: 20,
            height: 8,
        };
        let stats = presenter.upload(gl, SIZE, &after, Some(&[region])).unwrap();
        assert_eq!((stats.regions, stats.bytes, stats.reallocated), (1, 20 * 8 * 4, false));
        let mut expected = before.clone();
        for y in 5..13 {
            let row = (y * SIZE.0 as usize + 10) * 4..(y * SIZE.0 as usize + 30) * 4;
            expected[row.clone()].copy_from_slice(&after[row]);
        }
        assert_eq!(canvas.read_pixels(gl).unwrap(), expected);

        let window = GlTarget::window(SIZE);
        presenter.draw(gl, SIZE, None);
        assert_eq!(window.read_pixels(gl).unwrap(), expected, "the whole frame");
        presenter.upload(gl, SIZE, &after, None).unwrap();
        presenter.draw(gl, SIZE, Some(&[region]));
        assert_eq!(window.read_pixels(gl).unwrap(), expected, "only the region was copied");

        // The debug overlay is drawn straight onto the window, over the frame.
        let mut overlay = GlSceneRenderer::new(gl, level, SharedText::new()).unwrap();
        let mark = DisplayList::from_iter(vec![fill(
            "mark",
            Rect::new(200.0, 2.0, 30.0, 6.0),
            0.0,
            Color::rgb(1, 2, 3),
        )]);
        overlay.prepare(gl, &mark, &NoAssets, SIZE, BACKGROUND);
        overlay.draw_over(gl, &window);
        let shown = Frame::from_rgba(SIZE.0, SIZE.1, window.read_pixels(gl).unwrap()).unwrap();
        assert_eq!(shown.pixel(210, 4), Some([1, 2, 3, 255]));
        assert_eq!(shown.pixel(210, 155).map(|pixel| pixel[3]), Some(255));
        assert_ne!(shown.pixel(210, 155), Some([1, 2, 3, 255]));

        let wrong = presenter.upload(gl, SIZE, &before[4..], None);
        assert!(matches!(wrong, Err(GpuError::FrameSize { .. })), "{wrong:?}");
        let small = presenter.upload(gl, (4, 2), &[9; 32], Some(&[region])).unwrap();
        assert!(
            small.reallocated && small.bytes == 32,
            "a new size ignores the damage list"
        );
    }
}
