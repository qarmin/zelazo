use zelazo_ir::{Code, LineCap};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, Frame, RenderError};
use zelazo_scene::{DisplayList, MemoryAssets, NoAssets, Op, Part, Radii, Rgba8Image};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use crate::*;

#[test]
fn images_are_scaled_into_their_rect_and_missing_ones_leave_a_placeholder_and_a_diagnostic() {
    let image = Rgba8Image {
        width: 2,
        height: 2,
        data: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255],
    };
    let assets = MemoryAssets::default().with("logo", image);
    let op = |source: &str| Op::Image {
        rect: Rect::new(10.0, 10.0, 20.0, 20.0),
        source: source.into(),
        fit: zelazo_ir::MediaFit::Fill,
        tint: zelazo_theme::Color::white(),
        sampling: zelazo_ir::Sampling::Linear,
    };
    let mut renderer = CpuRenderer::new(SharedText::new());
    let shown = renderer
        .render(
            &DisplayList::from_iter([command(Part::Content, None, op("logo"))]),
            48,
            48,
            BACKGROUND,
            &assets,
        )
        .expect("valid");
    assert!(shown.diagnostics.is_empty());
    let (top_left, bottom_right) = (px(&shown.frame, 11, 11), px(&shown.frame, 28, 28));
    assert!(top_left[0] > 200 && top_left[1] < 60, "red corner: {top_left:?}");
    assert!(
        bottom_right.iter().take(3).all(|&c| c > 200),
        "white corner: {bottom_right:?}"
    );
    let missing = renderer
        .render(
            &DisplayList::from_iter([command(Part::Content, None, op("nope"))]),
            48,
            48,
            BACKGROUND,
            &NoAssets,
        )
        .expect("valid");
    assert!(missing.diagnostics.has(Code::MissingAsset));
    assert_ne!(px(&missing.frame, 20, 20), BG, "a placeholder is drawn");
}

#[test]
fn an_unusable_surface_is_a_typed_error() {
    let mut renderer = CpuRenderer::new(SharedText::new());
    let result = renderer.render(&DisplayList::default(), 0, 10, BACKGROUND, &NoAssets);
    assert!(matches!(result, Err(RenderError::InvalidSize { width: 0, height: 10 })));
}

#[test]
fn a_wide_border_and_square_corners_cover_exactly_their_pixels() {
    let rect = Rect::new(10.0, 10.0, 40.0, 20.0);
    let border = Op::Stroke {
        rect,
        radii: Radii::new([8.0, 0.0, 0.0, 8.0]),
        width: 3.0,
        color: RED,
    };
    let frame = render(vec![command(Part::Border, None, border)], 64, 64).frame;
    // The right corners are square: the corner pixels are the border's. The left ones are cut.
    assert_eq!((px(&frame, 49, 10), px(&frame, 49, 29)), (RED_PX, RED_PX));
    assert_eq!((px(&frame, 10, 10), px(&frame, 10, 29)), (BG, BG));
    // Three pixels wide on every side, then the inside.
    assert_eq!(
        (px(&frame, 30, 10), px(&frame, 30, 12), px(&frame, 30, 13)),
        (RED_PX, RED_PX, BG)
    );
    assert_eq!((px(&frame, 47, 20), px(&frame, 46, 20)), (RED_PX, BG));
    assert_eq!((px(&frame, 12, 20), px(&frame, 13, 20)), (RED_PX, BG));

    let fill = Op::Fill {
        rect,
        radii: Radii::new([8.0, 8.0, 0.0, 0.0]),
        color: RED,
    };
    let frame = render(vec![command(Part::Fill, None, fill)], 64, 64).frame;
    assert_eq!((px(&frame, 10, 10), px(&frame, 49, 10)), (BG, BG));
    assert_eq!((px(&frame, 10, 29), px(&frame, 49, 29)), (RED_PX, RED_PX));

    // Each corner its own radius: a wide cut at the top left, a small one at the bottom left, the right ones square.
    let fill = Op::Fill {
        rect,
        radii: Radii::new([12.0, 0.0, 0.0, 3.0]),
        color: RED,
    };
    let frame = render(vec![command(Part::Fill, None, fill)], 64, 64).frame;
    // vello_cpu leaks a few levels of coverage into pixels that lie entirely outside a curve (EXTERNAL_DEPS.md vello_cpu).
    assert!(close(px(&frame, 12, 12), BG), "{:?}", px(&frame, 12, 12));
    assert_eq!(px(&frame, 11, 28), RED_PX);
    assert_eq!((px(&frame, 49, 10), px(&frame, 49, 29)), (RED_PX, RED_PX));
    assert!(close(px(&frame, 10, 29), BG), "{:?}", px(&frame, 10, 29));
}

#[test]
fn a_dashed_line_with_square_ends_paints_its_dashes_and_leaves_its_gaps() {
    let line = Op::Polyline {
        rect: Rect::new(0.0, 0.0, 64.0, 64.0),
        points: vec![[10.0, 20.0], [50.0, 20.0]],
        width: 2.0,
        closed: false,
        breaks: Vec::new(),
        cap: LineCap::Butt,
        dash: Some([6.0, 4.0]),
        color: RED,
        turning: None,
    };
    let frame = render(vec![command(Part::Content, None, line)], 64, 64).frame;
    for x in 9..52 {
        let inside = (10..50).contains(&x) && (x - 10) % 10 < 6;
        let expected = if inside { RED_PX } else { BG };
        assert_eq!((px(&frame, x, 19), px(&frame, x, 20)), (expected, expected), "x {x}");
        assert_eq!((px(&frame, x, 18), px(&frame, x, 21)), (BG, BG), "x {x}");
    }
}

#[test]
fn a_video_frame_at_its_own_size_on_whole_pixels_is_the_same_as_sampled() {
    let (width, height) = (6, 4);
    let mut planes: Vec<u8> = (0..width * height).map(|i| (i * 37 % 251) as u8).collect();
    planes.extend((0..width * height / 2).map(|i| (90 + i * 13) as u8));
    let frame = zelazo_video::VideoFrame::i420(width, height, planes).unwrap();
    let image = Rgba8Image {
        width,
        height,
        data: frame.rgba8().to_vec(),
    };
    let assets = MemoryAssets::default().with("still", image).with_video("live", frame);
    let draw = |op: Op| {
        CpuRenderer::new(SharedText::new())
            .render(
                &DisplayList::from_iter([command(Part::Content, None, op)]),
                16,
                12,
                BACKGROUND,
                &assets,
            )
            .unwrap()
            .frame
    };
    for (x, y) in [(3.0, 5.0), (0.0, 0.0), (-2.0, -1.0), (13.0, 10.0)] {
        let rect = Rect::new(x, y, width as f32, height as f32);
        let copied = draw(Op::Video {
            rect,
            source: "live".into(),
            fit: zelazo_ir::MediaFit::Cover,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        });
        let sampled = draw(Op::Image {
            rect,
            source: "still".into(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        });
        assert_eq!(copied.data(), sampled.data(), "at {x},{y}");
    }
}

#[test]
fn a_video_frame_with_nearest_sampling_is_enlarged_in_blocks_and_a_linear_one_is_blended() {
    let planes = vec![20, 220, 120, 70, 128, 128];
    let frame = zelazo_video::VideoFrame::i420(2, 2, planes).unwrap();
    let assets = MemoryAssets::default().with_video("live", frame);
    let draw = |sampling| {
        CpuRenderer::new(SharedText::new())
            .render(
                &DisplayList::from_iter([command(
                    Part::Content,
                    None,
                    Op::Video {
                        rect: Rect::new(0.0, 0.0, 8.0, 8.0),
                        source: "live".into(),
                        fit: zelazo_ir::MediaFit::Fill,
                        tint: Color::white(),
                        sampling,
                    },
                )]),
                8,
                8,
                BACKGROUND,
                &assets,
            )
            .unwrap()
            .frame
    };
    let nearest = draw(zelazo_ir::Sampling::Nearest);
    assert_eq!(px(&nearest, 0, 0), px(&nearest, 3, 3));
    assert_eq!(px(&nearest, 4, 0), px(&nearest, 7, 3));
    assert_ne!(px(&nearest, 3, 3), px(&nearest, 4, 3));
    let linear = draw(zelazo_ir::Sampling::Linear);
    assert_ne!(px(&linear, 0, 0), px(&linear, 3, 3), "a blend, not a block");
}

#[test]
fn an_opaque_image_drawn_larger_keeps_the_pixels_of_sampling_it_in_full_renders_and_repaints() {
    let (width, height) = (5, 3);
    let data: Vec<u8> = (0..width * height)
        .flat_map(|i| [(i * 50 % 256) as u8, (i * 90 % 256) as u8, (255 - i * 17) as u8, 255])
        .collect();
    let image = Rgba8Image { width, height, data };
    let assets = MemoryAssets::default().with("page", image);
    let rect = Rect::new(4.0, 2.0, 13.0, 8.0);
    let list = DisplayList::from_iter([command(
        Part::Content,
        None,
        Op::Image {
            rect,
            source: "page".into(),
            fit: zelazo_ir::MediaFit::Fill,
            tint: Color::white(),
            sampling: zelazo_ir::Sampling::Linear,
        },
    )]);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let mut shown = renderer.render(&list, 24, 16, BACKGROUND, &assets).unwrap().frame;
    let expected = shown.clone();
    let again = renderer.render(&list, 24, 16, BACKGROUND, &assets).unwrap().frame;
    assert_eq!(again.data(), expected.data(), "from what was kept");
    renderer.repaint(&mut shown, &list, &[Rect::new(6.5, 3.0, 4.0, 9.0)], BACKGROUND, &assets);
    assert_eq!(shown.data(), expected.data(), "a region cut through it");
}

#[test]
fn a_repaint_under_an_opaque_fill_that_holds_the_region_skips_what_it_covers_and_gives_the_same_pixels() {
    let panel = |color: Color| {
        command(
            Part::Content,
            None,
            Op::Fill {
                rect: Rect::new(10.0, 10.0, 60.0, 50.0),
                radii: Radii::ZERO,
                color,
            },
        )
    };
    let commands = vec![
        command(Part::Content, None, fill_op(Rect::new(0.0, 0.0, 80.0, 80.0), 0.0, RED)),
        command(
            Part::Content,
            None,
            fill_op(Rect::new(5.0, 5.0, 30.0, 30.0), 6.0, Color::rgb(0, 0, 255)),
        ),
        panel(Color::rgb(0, 128, 0)),
        command(
            Part::Content,
            None,
            fill_op(Rect::new(20.5, 20.5, 10.0, 10.0), 3.0, RED),
        ),
        command(
            Part::Content,
            None,
            fill_op(Rect::new(20.0, 20.0, 50.0, 50.0), 0.0, Color::rgba(255, 255, 255, 128)),
        ),
        // Holds every region below, but its clip only the last one.
        command(
            Part::Content,
            Some(Rect::new(50.0, 50.0, 20.0, 20.0)),
            fill_op(Rect::new(0.0, 0.0, 80.0, 80.0), 0.0, Color::rgb(0, 0, 255)),
        ),
    ];
    let list = DisplayList::from_iter(commands);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let full = renderer
        .render(&list, 80, 80, BACKGROUND, &NoAssets)
        .expect("valid size");
    for (region, skipped) in [
        (Rect::new(12.0, 12.0, 40.0, 30.0), 2),
        (Rect::new(0.0, 0.0, 40.0, 40.0), 0),
        (Rect::new(52.0, 52.0, 10.0, 10.0), 5),
    ] {
        let mut again = Frame::new(80, 80).expect("valid size");
        let (_, stats) = renderer.repaint(
            &mut again,
            &list,
            &[Rect::new(0.0, 0.0, 80.0, 80.0)],
            BACKGROUND,
            &NoAssets,
        );
        assert_eq!(stats.skipped, 0);
        let (_, stats) = renderer.repaint(&mut again, &list, &[region], BACKGROUND, &NoAssets);
        assert!(stats.skipped >= skipped, "{region:?}: {stats:?}");
        assert_eq!(again, full.frame, "{region:?}");
    }
}

#[test]
fn an_image_is_placed_by_its_fit() {
    let (red, blue) = ([255, 0, 0, 255], [0, 0, 255, 255]);
    let image = Rgba8Image {
        width: 2,
        height: 1,
        data: [red, blue].concat(),
    };
    let assets = MemoryAssets::default().with("wide", image);
    let draw = |fit: zelazo_ir::MediaFit| {
        let op = Op::Image {
            rect: Rect::new(0.0, 0.0, 20.0, 20.0),
            source: "wide".into(),
            fit,
            tint: zelazo_theme::Color::white(),
            sampling: zelazo_ir::Sampling::Nearest,
        };
        CpuRenderer::new(SharedText::new())
            .render(
                &DisplayList::from_iter([command(Part::Content, None, op)]),
                20,
                20,
                BACKGROUND,
                &assets,
            )
            .expect("valid")
            .frame
    };
    let contain = draw(zelazo_ir::MediaFit::Contain);
    assert_eq!(px(&contain, 2, 2), BG, "bars above and below a whole picture");
    assert_eq!(px(&contain, 5, 10)[..3], red[..3]);
    assert_eq!(px(&contain, 15, 10)[..3], blue[..3]);
    let cover = draw(zelazo_ir::MediaFit::Cover);
    assert_eq!(px(&cover, 2, 2)[..3], red[..3], "the box is covered");
    assert_eq!(px(&cover, 17, 17)[..3], blue[..3]);
}
