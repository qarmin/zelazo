use zelazo_ir::{NodeKey, TextDecoration, TextPlacement};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{CpuRenderer, compare};
use zelazo_scene::{Command, Damage, DisplayList, NoAssets, Op, Part, Radii, diff};
use zelazo_text::SharedText;
use zelazo_theme::{Color, TextRaster, Theme};

const BACKGROUND: Color = Color::rgb(20, 22, 26);
const SIZE: (u32, u32) = (320, 200);
const VIEW: Rect = Rect {
    x: 10.0,
    y: 30.0,
    width: 300.0,
    height: 160.0,
};

fn fill(key: &str, part: Part, clip: Option<Rect>, rect: Rect, radius: f32, color: Color) -> Command {
    let op = Op::Fill {
        rect,
        radii: Radii::all(radius),
        color,
    };
    Command::new(NodeKey::new(key), part, clip, op)
}

fn text(key: &str, clip: Option<Rect>, rect: Rect, content: &str) -> Command {
    let typography = Theme::dark().typography.get("body").cloned().expect("body style");
    let op = Op::Text {
        ink: None,
        rect,
        wrap: None,
        text: content.into(),
        typography,
        placement: TextPlacement::default(),
        color: Color::rgb(230, 230, 230),
        spans: Vec::new(),
        raster: TextRaster::PLAIN,
        decoration: TextDecoration::NONE,
    };
    Command::new(NodeKey::new(key), Part::Content, clip, op)
}

/// A header over a rounded, bordered list of rows scrolled down by `offset`, each a plain fill (or none, showing the list's corners), a rounded chip, a translucent one off the pixel grid and a label clipped by
/// the row (some by the list alone), a badge on one row that goes away, and a scroll bar thumb that moves its own way.
fn rows(offset: f32, label_x: f32) -> DisplayList {
    let mut commands = vec![
        fill(
            "window",
            Part::Fill,
            None,
            Rect::new(0.0, 0.0, 320.0, 200.0),
            0.0,
            Color::rgb(30, 32, 40),
        ),
        text("header", None, Rect::new(12.0, 6.0, 200.0, 18.0), "Patients"),
        fill("view", Part::Fill, None, VIEW, 8.0, Color::rgb(40, 44, 52)),
    ];
    // Only the list with a fractional label has a border, so the corners of the fill alone are seen in the other.
    let border = Command::new(
        NodeKey::new("view"),
        Part::Border,
        None,
        Op::Stroke {
            rect: VIEW,
            radii: Radii::all(8.0),
            width: 1.0,
            color: Color::rgb(90, 96, 110),
        },
    );
    if label_x.fract() != 0.0 {
        commands.push(border);
    }
    for row in 0..40_u8 {
        let y = VIEW.y + f32::from(row) * 22.0 - offset;
        let key = format!("row-{row}");
        let Some(own) = Rect::new(10.0, y, 300.0, 20.0).intersect(VIEW) else {
            continue;
        };
        let clip = if row % 5 == 4 { Some(VIEW) } else { Some(own) };
        let shade = if row % 2 == 0 { 60 } else { 70 };
        if row % 3 != 0 {
            commands.push(fill(
                &key,
                Part::Fill,
                clip,
                Rect::new(12.0, y, 280.0, 20.0),
                0.0,
                Color::rgb(shade, 64, 80),
            ));
        }
        commands.push(fill(
            &key,
            Part::Border,
            clip,
            Rect::new(240.0, y + 3.0, 40.0, 14.0),
            4.0,
            Color::rgb(120, 200, 90),
        ));
        commands.push(text(
            &key,
            clip,
            Rect::new(label_x, y + 1.0, 200.0, 18.0),
            &format!("Row {row} Ag"),
        ));
        let odd = Rect::new(150.37, y + 2.71, 30.0, 15.3);
        commands.push(fill(&key, Part::Focus, clip, odd, 5.3, Color::rgba(200, 90, 240, 200)));
        if row == 6 && offset < 25.0 {
            commands.push(fill(
                &key,
                Part::Focus,
                clip,
                Rect::new(200.0, y + 2.0, 16.0, 16.0),
                0.0,
                Color::rgb(250, 90, 40),
            ));
        }
    }
    let thumb = Rect::new(300.0, VIEW.y + offset / 6.0, 6.0, 30.0);
    commands.push(fill(
        "view",
        Part::VerticalScrollBar,
        Some(VIEW),
        thumb,
        3.0,
        Color::rgb(200, 200, 200),
    ));
    DisplayList::from_iter(commands)
}

#[test]
fn moving_the_pixels_of_a_scrolled_list_gives_the_pixels_of_painting_it_again() {
    for label_x in [16.0, 16.3] {
        let text = SharedText::new();
        let mut renderer = CpuRenderer::new(text);
        let mut shown = rows(0.0, label_x);
        let mut frame = renderer
            .render(&shown, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
            .expect("valid size")
            .frame;
        let mut scrolled = 0;
        for offset in [
            22.0, 30.0, 37.0, 30.0, 130.0, 129.0, 300.0, 0.5, 10.5, 2.0, 70.0, 66.0, 60.0, 44.0,
        ] {
            let next = rows(offset, label_x);
            let changes = diff(&shown, &next);
            let Damage::Regions(regions) = &changes.damage else {
                panic!("a scroll repaints regions");
            };
            scrolled += usize::from(changes.scroll.is_some());
            renderer.repaint_scrolled(
                &mut frame,
                (&shown, &next),
                (regions, changes.scroll),
                BACKGROUND,
                &NoAssets,
            );
            let expected = renderer
                .render(&next, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
                .expect("valid size")
                .frame;
            let result = compare(&frame, &expected, 0).expect("same size");
            assert!(
                result.is_identical(),
                "offset {offset}, label at {label_x}: {} pixels differ at {:?}",
                result.differing,
                result.bounds
            );
            shown = next;
        }
        assert!(scrolled >= 6, "{scrolled} frames moved pixels");
    }
}

/// Rows that move down by more than the height of a box that stays where it is and is drawn over them (a status
/// bar over a page that grew): the pixels moved into the box come from above it, where it was not.
fn under_a_box(top: f32) -> DisplayList {
    let mut commands = vec![fill(
        "window",
        Part::Fill,
        None,
        Rect::new(0.0, 0.0, 320.0, 200.0),
        0.0,
        Color::rgb(30, 32, 40),
    )];
    for row in 0..6_u8 {
        let y = top + f32::from(row) * 12.0;
        let shade = 60 + 20 * row;
        commands.push(fill(
            &format!("row-{row}"),
            Part::Fill,
            None,
            Rect::new(20.0, y, 200.0, 8.0),
            0.0,
            Color::rgb(shade, 90, 160),
        ));
    }
    commands.push(fill(
        "status",
        Part::Fill,
        None,
        Rect::new(10.0, 120.0, 300.0, 30.0),
        6.0,
        Color::rgb(50, 54, 62),
    ));
    DisplayList::from_iter(commands)
}

#[test]
fn a_box_that_stays_over_moved_rows_is_painted_again_where_they_moved_in() {
    let text = SharedText::new();
    let mut renderer = CpuRenderer::new(text);
    let shown = under_a_box(40.0);
    let mut frame = renderer
        .render(&shown, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("valid size")
        .frame;
    let next = under_a_box(107.0);
    let changes = diff(&shown, &next);
    let Damage::Regions(regions) = &changes.damage else {
        panic!("a move repaints regions");
    };
    assert!(changes.scroll.is_some(), "the rows moved alike, so pixels move");
    renderer.repaint_scrolled(
        &mut frame,
        (&shown, &next),
        (regions, changes.scroll),
        BACKGROUND,
        &NoAssets,
    );
    let expected = renderer
        .render(&next, SIZE.0, SIZE.1, BACKGROUND, &NoAssets)
        .expect("valid size")
        .frame;
    let result = compare(&frame, &expected, 0).expect("same size");
    assert!(
        result.is_identical(),
        "{} pixels differ at {:?}",
        result.differing,
        result.bounds
    );
}
