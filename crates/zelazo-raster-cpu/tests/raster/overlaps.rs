//! An opaque square fill in a rounded clip does not cover the clip's corners, so what lies under it still shows there
//! (a timeline's pending marker under its playhead at the bar's corner).

use zelazo_layout::Rect;
use zelazo_raster_cpu::CpuRenderer;
use zelazo_scene::{DisplayList, NoAssets, Part, Radii};
use zelazo_text::SharedText;
use zelazo_theme::Color;

use crate::{BACKGROUND, command, fill_op};

fn fill(rect: Rect, radius: f32, color: Color) -> zelazo_scene::Command {
    command(Part::Fill, None, fill_op(rect, radius, color))
}

fn in_rounded_bar(rect: Rect, color: Color) -> zelazo_scene::Command {
    let bar = Rect::new(0.0, 0.0, 120.0, 28.0);
    command(Part::Content, Some(bar), fill_op(rect, 0.0, color)).rounded_clip(Radii::all(4.0))
}

#[test]
fn a_fill_under_an_equal_one_in_a_rounded_corner_repaints_like_a_full_render() {
    let colour = Color::rgb(245, 165, 36);
    let playhead = Rect::new(0.0, 0.0, 2.0, 28.0);
    let marker = Rect::new(0.0, 0.0, 2.0, 28.0);
    let bar = fill(Rect::new(0.0, 0.0, 120.0, 28.0), 4.0, Color::rgb(37, 41, 50));
    let before = DisplayList::from_iter([bar.clone(), in_rounded_bar(playhead, Color::rgb(230, 232, 236))]);
    let after = DisplayList::from_iter([
        bar,
        in_rounded_bar(marker, colour),
        in_rounded_bar(playhead, Color::rgb(230, 232, 236)),
    ]);
    let mut renderer = CpuRenderer::new(SharedText::new());
    let mut frame = renderer.render(&before, 64, 64, BACKGROUND, &NoAssets).unwrap().frame;
    let full = renderer.render(&after, 64, 64, BACKGROUND, &NoAssets).unwrap().frame;
    renderer.repaint(&mut frame, &after, &[marker], BACKGROUND, &NoAssets);
    assert_eq!(frame, full);
}
