use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op};
use zelazo_theme::Color;

use crate::fixture::{bench, list};

fn fill(rect: Rect, color: Color) -> (Option<Rect>, Op) {
    (
        None,
        Op::Fill {
            rect,
            radii: zelazo_scene::Radii::only(0.0, [true; 4]),
            color,
        },
    )
}

/// Bars of two colors, four pixels each, under a frosted panel with round corners, square bottom corners and a
/// clip, and a second backdrop over the first, faded to two thirds.
pub(crate) fn frosted() -> DisplayList {
    let mut commands: Vec<_> = (0..30)
        .map(|bar| {
            let color = if bar % 2 == 0 {
                Color::rgb(240, 200, 40)
            } else {
                Color::rgb(20, 40, 160)
            };
            fill(Rect::new(bar as f32 * 8.0, 0.0, 4.0, 160.0), color)
        })
        .collect();
    let backdrop = |rect, radius, corners, (blur, tint), clip| {
        (
            clip,
            Op::Backdrop {
                rect,
                radii: zelazo_scene::Radii::only(radius, corners),
                blur,
                tint,
            },
        )
    };
    let square_bottom = [true, true, false, false];
    commands.extend([
        backdrop(
            Rect::new(20.5, 10.25, 120.0, 70.0),
            12.0,
            [true; 4],
            (4.0, Color::white()),
            None,
        ),
        fill(Rect::new(20.5, 10.25, 120.0, 70.0), Color::rgba(255, 255, 255, 60)),
        backdrop(
            Rect::new(100.0, 60.0, 120.0, 80.0),
            8.0,
            square_bottom,
            (2.5, Color::rgba(255, 255, 255, 170)),
            Some(Rect::new(0.0, 0.0, 200.0, 150.0)),
        ),
    ]);
    list(commands)
}

#[test]
fn a_backdrop_blurs_what_lies_under_it_as_the_reference_does() {
    let Some(mut bench) = bench() else { return };
    let scene = frosted();
    let (result, stats) = bench.against_reference(&scene, 3);
    assert!(result.percent() < 0.5 && result.max_delta <= 48, "{result:?}");
    let (drawn, _) = bench.draw(&scene);
    let pixels = (40..80).map(|x| drawn.pixel(x, 40).expect("a pixel inside the panel"));
    let reds: Vec<u8> = pixels.map(|[red, ..]| red).collect();
    let (least, most) = (
        reds.iter().min().copied().unwrap_or(0),
        reds.iter().max().copied().unwrap_or(0),
    );
    assert!(most - least < 60, "the bars mixed into one color: {reds:?}");
    assert_eq!(
        drawn.pixel(10, 150),
        Some([20, 40, 160, 255]),
        "outside, the bars are as they were"
    );
    assert_eq!(stats.textures, 0, "a backdrop's box is not a picture");
}
