//! A long text of which only the changed rows are painted again looks as painted whole.

use zelazo_ir::{NodeKey, TextAlign, TextDecoration, TextOverflow, TextPlacement};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, ShapedInk, compare};
use zelazo_scene::{Command, Damage, Differ, DisplayList, NoAssets, Op, Part, SpanPaint, TextInk};
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextRaster, Theme};

const BACKGROUND: Color = Color::rgb(20, 22, 26);
const SIZE: (u32, u32) = (300, 260);

fn page(ink: &dyn TextInk, text: &str, change: impl FnOnce(&mut Op)) -> DisplayList {
    let mut op = Op::Text {
        ink: None,
        rect: Rect::new(10.0, 8.0, 240.0, 240.0),
        wrap: None,
        text: text.into(),
        typography: Theme::dark().typography.get("body").cloned().expect("body style"),
        placement: TextPlacement::default(),
        color: Color::rgb(230, 230, 230),
        spans: Vec::new(),
        raster: TextRaster::PLAIN,
        decoration: TextDecoration::NONE,
    };
    change(&mut op);
    let reach = ink.reach(&op);
    if let Op::Text { ink, .. } = &mut op {
        *ink = reach;
    }
    DisplayList::from_iter([Command::new(NodeKey::new("text"), Part::Content, None, op)])
}

fn red(start: u32, end: u32) -> impl FnOnce(&mut Op) {
    move |op| {
        if let Op::Text { spans, .. } = op {
            spans.push(SpanPaint {
                start,
                end,
                color: Some(Color::rgb(255, 0, 0)),
                ..SpanPaint::default()
            });
        }
    }
}

fn aligned(vertical: TextAlign) -> impl FnOnce(&mut Op) {
    move |op| {
        if let Op::Text { placement, .. } = op {
            placement.vertical = vertical;
        }
    }
}

fn underlined(op: &mut Op) {
    if let Op::Text { decoration, .. } = op {
        decoration.underline = true;
    }
}

#[test]
fn the_changed_rows_painted_again_give_the_picture_of_the_whole_text() {
    const TEXT: &str =
        "\u{c5}ngstr\u{f6}m, jumpy g\u{119}\nsecond line that is long enough to be broken once\n\nfourth\nfifth";
    let shared = SharedText::new();
    let ink = ShapedInk {
        text: &shared,
        fonts: 0,
    };
    let letter = TEXT.replace("fourth", "fo\u{17b}urth");
    let broken = TEXT.replace("line that", "line that has more words and");
    let shorter = TEXT.replace("\n\n", "\n");
    let steps = [
        (page(&ink, TEXT, |_| {}), 0.0..=0.0),
        (page(&ink, &letter, |_| {}), 1.0..=40.0),
        (page(&ink, TEXT, |_| {}), 1.0..=40.0),
        (page(&ink, &format!("{TEXT}\n"), |_| {}), 0.0..=0.0),
        (page(&ink, &broken, |_| {}), 60.0..=150.0),
        (page(&ink, &shorter, |_| {}), 60.0..=150.0),
        (page(&ink, "", |_| {}), 60.0..=150.0),
        (page(&ink, TEXT, |_| {}), 60.0..=150.0),
        (page(&ink, TEXT, red(0, 4)), 1.0..=40.0),
        (page(&ink, TEXT, aligned(TextAlign::End)), 60.0..=260.0),
        (page(&ink, &letter, aligned(TextAlign::End)), 1.0..=40.0),
        (page(&ink, &letter, underlined), 60.0..=260.0),
        (page(&ink, TEXT, underlined), 60.0..=260.0),
    ];
    let mut renderer = CpuRenderer::new(shared.clone());
    let mut differ = Differ::default();
    let mut shown: Option<(&DisplayList, zelazo_raster_cpu::Frame)> = None;
    for (step, (next, high)) in steps.iter().enumerate() {
        let whole = renderer
            .render(next, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
            .expect("valid size")
            .frame;
        if let Some((before, mut frame)) = shown.take() {
            let changes = differ.diff(before, next, &ink);
            let regions = match changes.damage {
                Damage::None => Vec::new(),
                Damage::Regions(regions) => regions,
                Damage::Full => panic!("one command keeps its order"),
            };
            let painted: f32 = regions.iter().map(|region| region.height).sum();
            assert!(high.contains(&painted), "step {step}: {painted} rows, not {high:?}");
            renderer.repaint_scrolled(&mut frame, (before, next), (&regions, None), BACKGROUND, &NoAssets);
            let result = compare(&frame, &whole, 0).expect("same size");
            assert!(result.is_identical(), "step {step} differs at {:?}", result.bounds);
        }
        shown = Some((next, whole));
    }
}

fn clipped(width: f32) -> impl FnOnce(&mut Op) {
    move |op| {
        if let Op::Text { rect, placement, .. } = op {
            rect.width = width;
            placement.overflow = TextOverflow::Clip;
        }
    }
}

#[test]
fn a_clipped_line_shows_more_of_itself_in_a_wider_box() {
    let text = SharedText::new();
    let ink = ShapedInk { text: &text, fonts: 0 };
    let line = "A line longer than the narrow box it stands in";
    let (narrow, wide) = (page(&ink, line, clipped(80.0)), page(&ink, line, clipped(200.0)));
    for (before, after) in [(&narrow, &wide), (&wide, &narrow)] {
        assert_ne!(Differ::default().diff(before, after, &ink).damage, Damage::None);
    }
}
