use zelazo_ir::NodeKey;
use zelazo_layout::{Rect, UNBOUNDED};
use zelazo_raster_cpu::{CpuRenderer, Frame};
use zelazo_scene::{Command, DisplayList, NoAssets, Op, Part, Radii, SpanPaint};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Shadow, Theme};

mod fuzz_regions;
mod images;
mod levels;
mod overlaps;
mod regions;

const BACKGROUND: Color = Color::rgb(20, 22, 26);
const RED: Color = Color::rgb(255, 0, 0);

fn command(part: Part, clip: Option<Rect>, op: Op) -> Command {
    Command::new(NodeKey::new("n"), part, clip, op)
}

fn fill_op(rect: Rect, radius: f32, color: Color) -> Op {
    Op::Fill {
        rect,
        radii: Radii::all(radius),
        color,
    }
}

fn render(commands: Vec<Command>, width: u32, height: u32) -> zelazo_raster_cpu::Rendered {
    let mut renderer = CpuRenderer::new(SharedText::new());
    renderer
        .render(&DisplayList::from_iter(commands), width, height, BACKGROUND, &NoAssets)
        .expect("valid size")
}

fn px(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    frame.pixel(x, y).expect("inside the frame")
}

/// Levels of coverage `vello_cpu` puts on pixels that lie outside a curve (`EXTERNAL_DEPS.md` `vello_cpu`).
const LEAK: u8 = 8;

/// Whether two pixels differ by at most the leak in every channel.
fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= LEAK)
}

const BG: [u8; 4] = [20, 22, 26, 255];
const RED_PX: [u8; 4] = [255, 0, 0, 255];

#[test]
fn a_square_fill_covers_exactly_its_pixels() {
    let frame = render(
        vec![command(
            Part::Fill,
            None,
            fill_op(Rect::new(10.0, 10.0, 20.0, 10.0), 0.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!((px(&frame, 10, 10), px(&frame, 29, 19)), (RED_PX, RED_PX));
    assert_eq!(
        (
            px(&frame, 9, 10),
            px(&frame, 30, 10),
            px(&frame, 10, 9),
            px(&frame, 10, 20)
        ),
        (BG, BG, BG, BG)
    );
}

#[test]
fn rounded_corners_cut_the_corner_and_stay_symmetric() {
    let frame = render(
        vec![command(
            Part::Fill,
            None,
            fill_op(Rect::new(10.0, 10.0, 40.0, 40.0), 10.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!(px(&frame, 10, 10), BG, "the corner pixel is outside the arc");
    assert_eq!(px(&frame, 30, 30), RED_PX);
    assert_eq!(px(&frame, 30, 10), RED_PX, "the straight edge is untouched");
    for offset in 0..40 {
        let (a, b) = (px(&frame, 10 + offset, 10), px(&frame, 49 - offset, 10));
        assert!(
            a.iter().zip(b).all(|(l, r)| l.abs_diff(r) <= 24),
            "row 10 mirrored at {offset}: {a:?} {b:?} (the rasterizer's coverage is not exactly mirrored)"
        );
    }
}

#[test]
fn a_border_stays_inside_the_rect() {
    let stroke = Op::Stroke {
        rect: Rect::new(10.0, 10.0, 30.0, 30.0),
        radii: Radii::ZERO,
        width: 1.0,
        color: Color::rgb(255, 255, 255),
    };
    let frame = render(vec![command(Part::Border, None, stroke)], 64, 64).frame;
    let white = [255, 255, 255, 255];
    assert_eq!(
        (px(&frame, 10, 10), px(&frame, 39, 39), px(&frame, 25, 10)),
        (white, white, white)
    );
    assert_eq!(
        (
            px(&frame, 11, 11),
            px(&frame, 25, 25),
            px(&frame, 40, 40),
            px(&frame, 9, 9)
        ),
        (BG, BG, BG, BG)
    );
}

#[test]
fn a_clip_limits_where_a_command_can_paint() {
    let clip = Some(Rect::new(10.0, 10.0, 20.0, 20.0));
    let frame = render(
        vec![command(
            Part::Fill,
            clip,
            fill_op(Rect::new(0.0, 0.0, 100.0, 100.0), 0.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!((px(&frame, 15, 15), px(&frame, 29, 29)), (RED_PX, RED_PX));
    assert_eq!((px(&frame, 5, 5), px(&frame, 30, 15), px(&frame, 15, 30)), (BG, BG, BG));
}

#[test]
fn a_clip_with_an_unbounded_axis_still_clips_the_other_axis() {
    let horizontal_band = Some(Rect::new(-UNBOUNDED / 2.0, 10.0, UNBOUNDED, 20.0));
    let frame = render(
        vec![command(
            Part::Fill,
            horizontal_band,
            fill_op(Rect::new(0.0, 0.0, 64.0, 64.0), 0.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!(
        (px(&frame, 5, 15), px(&frame, 60, 29)),
        (RED_PX, RED_PX),
        "inside the band, across the whole width"
    );
    assert_eq!(
        (px(&frame, 5, 9), px(&frame, 5, 30)),
        (BG, BG),
        "above and below the band"
    );
    let vertical_band = Some(Rect::new(10.0, -UNBOUNDED / 2.0, 20.0, UNBOUNDED));
    let frame = render(
        vec![command(
            Part::Fill,
            vertical_band,
            fill_op(Rect::new(0.0, 0.0, 64.0, 64.0), 0.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!(
        (
            px(&frame, 15, 5),
            px(&frame, 29, 60),
            px(&frame, 9, 5),
            px(&frame, 30, 5)
        ),
        (RED_PX, RED_PX, BG, BG)
    );
}

#[test]
fn a_clip_entirely_off_the_surface_hides_the_command() {
    let far = Some(Rect::new(500.0, 500.0, 10.0, 10.0));
    let frame = render(
        vec![command(
            Part::Fill,
            far,
            fill_op(Rect::new(0.0, 0.0, 64.0, 64.0), 0.0, RED),
        )],
        64,
        64,
    )
    .frame;
    assert_eq!(px(&frame, 10, 10), BG);
}

#[test]
fn a_blurred_shadow_darkens_around_the_box_and_fades_with_distance() {
    let shadow = Shadow {
        x: 0.0,
        y: 0.0,
        blur: 8.0,
        spread: 0.0,
        color: Color::rgba(0, 0, 0, 200),
    };
    let shadow_op = Op::Shadow {
        rect: Rect::new(40.0, 40.0, 40.0, 40.0),
        radii: Radii::ZERO,
        shadow,
    };
    let frame = render(vec![command(Part::Shadow, None, shadow_op)], 120, 120).frame;
    let (near, far, corner, inside) = (
        px(&frame, 39, 60)[0],
        px(&frame, 35, 60)[0],
        px(&frame, 2, 2),
        px(&frame, 60, 60)[0],
    );
    assert!(
        inside < near && near < far && far < 20,
        "darker towards the box: {inside} {near} {far}"
    );
    assert_eq!(corner, BG, "beyond the reach nothing changes");
}

#[test]
fn text_paints_inside_its_box_only_and_is_deterministic() {
    let typography = Theme::dark().typography.get("body").cloned().expect("body style");
    let text = |color: Color| Op::Text {
        ink: None,
        wrap: None,
        raster: zelazo_theme::TextRaster::PLAIN,
        placement: zelazo_ir::TextPlacement::default(),
        rect: Rect::new(10.0, 10.0, 100.0, 20.0),
        text: "Hello".into(),
        typography: typography.clone(),
        color,
        spans: Vec::new(),
        decoration: zelazo_ir::TextDecoration::NONE,
    };
    let white = Color::rgb(255, 255, 255);
    let first = render(vec![command(Part::Content, None, text(white))], 128, 48);
    let second = render(vec![command(Part::Content, None, text(white))], 128, 48);
    assert_eq!(first.frame, second.frame);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert_eq!(first.stats.glyphs, 5);
    let inked: Vec<(u32, u32)> = (0..48)
        .flat_map(|y| (0..128).map(move |x| (x, y)))
        .filter(|&(x, y)| px(&first.frame, x, y) != BG)
        .collect();
    assert!(inked.len() > 40, "{}", inked.len());
    assert!(
        inked
            .iter()
            .all(|&(x, y)| (10..110).contains(&x) && (10..30).contains(&y)),
        "ink outside the box"
    );
    let clipped = render(
        vec![command(
            Part::Content,
            Some(Rect::new(10.0, 10.0, 12.0, 20.0)),
            text(white),
        )],
        128,
        48,
    )
    .frame;
    assert!(
        (22..128).all(|x| (0..48).all(|y| px(&clipped, x, y) == BG)),
        "nothing right of the clip"
    );
}

#[test]
fn a_span_paints_its_glyphs_in_its_own_color_and_the_rest_keeps_the_text_color() {
    let typography = Theme::dark().typography.get("body").cloned().expect("body style");
    let shaped = zelazo_text::TextEngine::new().shape("Hello", &typography, None);
    let starts: Vec<f32> = shaped
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .map(|g| 10.0 + g.x)
        .collect();
    let (from, to) = (starts[1], starts[3]);
    let op = Op::Text {
        ink: None,
        wrap: None,
        raster: zelazo_theme::TextRaster::PLAIN,
        placement: zelazo_ir::TextPlacement::default(),
        rect: Rect::new(10.0, 10.0, 100.0, 20.0),
        text: "Hello".into(),
        typography,
        color: Color::rgb(255, 255, 255),
        decoration: zelazo_ir::TextDecoration::NONE,
        spans: vec![SpanPaint {
            start: 1,
            end: 3,
            color: Some(RED),
            ..SpanPaint::default()
        }],
    };
    let frame = render(vec![command(Part::Content, None, op)], 128, 48).frame;
    let inked: Vec<(u32, [u8; 4])> = (0..48)
        .flat_map(|y| (0..128).map(move |x| (x, y)))
        .map(|(x, y)| (x, px(&frame, x, y)))
        .filter(|(_, pixel)| *pixel != BG)
        .collect();
    let red: Vec<u32> = inked
        .iter()
        .filter(|(_, [r, g, ..])| *r > g.saturating_add(40))
        .map(|(x, _)| *x)
        .collect();
    let white: Vec<u32> = inked
        .iter()
        .filter(|(_, [r, g, ..])| r.abs_diff(*g) <= 6 && *r > 80)
        .map(|(x, _)| *x)
        .collect();
    assert!(
        red.len() > 20 && white.len() > 20,
        "{} red, {} white",
        red.len(),
        white.len()
    );
    let inside = |x: u32, margin: f32| (x as f32) >= from - margin && (x as f32) < to + margin;
    assert!(
        red.iter().all(|x| inside(*x, 1.0)),
        "red only over 'el' ({from}..{to}): {red:?}"
    );
    assert!(
        white.iter().all(|x| !inside(*x, -1.0)),
        "no white over 'el' ({from}..{to}): {white:?}"
    );
}

#[test]
fn a_text_with_more_lines_than_its_box_holds_paints_nothing_outside_its_bounds() {
    let typography = Theme::dark().typography.get("body").cloned().expect("body style");
    // Too narrow for its words: they wrap into more lines than the two the box is tall.
    let squeezed = command(
        Part::Content,
        None,
        Op::Text {
            ink: None,
            wrap: None,
            raster: zelazo_theme::TextRaster::PLAIN,
            placement: zelazo_ir::TextPlacement::default(),
            rect: Rect::new(20.0, 10.0, 40.0, 40.0),
            text: "Add 100 000 lines of text".into(),
            typography,
            color: Color::rgb(255, 255, 255),
            spans: Vec::new(),
            decoration: zelazo_ir::TextDecoration::NONE,
        },
    );
    let bounds = squeezed.bounds().expect("on the surface");
    let list = DisplayList::from_iter([squeezed]);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let full = renderer
        .render(&list, 100, 140, BACKGROUND, &NoAssets)
        .expect("valid size");
    let inked = |frame: &Frame, inside: bool| {
        (0..140)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let within = (x as f32) >= bounds.x.floor()
                    && (x as f32) < bounds.right().ceil()
                    && (y as f32) >= bounds.y.floor()
                    && (y as f32) < bounds.bottom().ceil();
                within == inside && px(frame, x, y) != BG
            })
            .count()
    };
    assert!(inked(&full.frame, true) > 100, "the lines that fit are painted");
    assert_eq!(inked(&full.frame, false), 0, "ink outside the bounds of the command");
    // So a repaint of a region below the box, which the command's bounds do not reach, equals the full render.
    let mut again = full.frame.clone();
    renderer.repaint(
        &mut again,
        &list,
        &[Rect::new(0.0, 60.0, 100.0, 80.0)],
        BACKGROUND,
        &NoAssets,
    );
    assert_eq!(again, full.frame);
}
