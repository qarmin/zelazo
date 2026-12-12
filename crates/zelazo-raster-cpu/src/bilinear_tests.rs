use tiny_skia::{BlendMode, FilterQuality, Paint, Pattern, Pixmap, PixmapPaint, SpreadMode, Transform};
use zelazo_layout::Rect;

use super::{Edges, fill_bilinear};
use crate::clip::Clip;
use crate::renderer::Surface;

fn picture(width: u32, height: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(width, height).expect("size");
    for (index, pixel) in pixmap.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let index = index as u32;
        *pixel = [
            (index * 37 % 256) as u8,
            (index * 101 % 256) as u8,
            (index * 13 / 7 % 256) as u8,
            255,
        ];
    }
    pixmap
}

fn tiny_skia_bilinear(target: &mut Pixmap, source: &Pixmap, placed: [f32; 4], edges: Edges) {
    let [x, y, width, height] = placed;
    let transform = Transform::from_row(
        width / source.width() as f32,
        0.0,
        0.0,
        height / source.height() as f32,
        x,
        y,
    );
    if matches!(edges, Edges::Rounded) {
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            blend_mode: BlendMode::Source,
            ..PixmapPaint::default()
        };
        target.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
        return;
    }
    let centred = |edge: f32| (edge - 0.5).ceil();
    let area =
        tiny_skia::Rect::from_ltrb(centred(x), centred(y), centred(x + width), centred(y + height)).expect("area");
    let paint = Paint {
        shader: Pattern::new(
            source.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.0,
            transform,
        ),
        blend_mode: BlendMode::Source,
        anti_alias: false,
        ..Paint::default()
    };
    target.fill_rect(area, &paint, Transform::identity(), None);
}

#[test]
fn an_opaque_picture_gets_the_pixels_of_tiny_skias_bilinear_pattern_and_its_edges() {
    let cases = [
        ((480, 270), [3.0, 2.0, 420.333, 236.25]),
        ((480, 270), [0.5, 1.25, 427.0, 240.0]),
        ((64, 48), [7.7, 3.1, 171.4, 99.9]),
        ((33, 17), [1.0, 1.0, 33.5, 16.5]),
        ((200, 100), [-20.25, -10.5, 250.0, 130.0]),
        ((5, 3), [2.0, 2.0, 100.0, 60.0]),
        ((256, 192), [10.5, 90.25, 60.0, 45.0]),
        ((64, 64), [20.4999, 7.5001, 40.75, 30.5]),
    ];
    for (((width, height), placed), edges) in cases
        .into_iter()
        .flat_map(|case| [(case, Edges::Centres), (case, Edges::Rounded)])
    {
        let source = picture(width, height);
        let mut expected = Pixmap::new(260, 160).expect("size");
        expected.fill(tiny_skia::Color::from_rgba8(9, 9, 9, 255));
        let mut drawn = expected.clone();
        tiny_skia_bilinear(&mut expected, &source, placed, edges);
        let mut surface = Surface {
            pixmap: &mut drawn,
            clip: Clip::reusing(None),
            region: None,
        };
        let [x, y, w, h] = placed;
        let shown = Rect::new(x, y, w, h);
        fill_bilinear(&mut surface, (shown, placed, edges), source.as_ref(), true);
        let differing = drawn.data().iter().zip(expected.data()).filter(|(a, b)| a != b).count();
        assert_eq!(differing, 0, "{width}x{height} at {placed:?}, {edges:?}");
    }
}
