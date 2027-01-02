use zelazo_ir::{MediaFit, NineSlice, NodeKey, Sampling};
use zelazo_layout::Rect;
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Command, DisplayList, MemoryAssets, Op, Part, Rgba8Image};
use zelazo_theme::Color;

pub const SIDE: u32 = 9;
/// The one row and column between the borders.
const MIDDLE: u32 = 4;
const INSIDE: [u8; 4] = [20, 60, 200, 255];

/// A frame with a single row and column between its borders: another color at every texel of the borders, one inside.
fn framed() -> Rgba8Image {
    let data = (0..SIDE * SIDE)
        .flat_map(|at| {
            let (x, y) = (at % SIDE, at / SIDE);
            if (x, y) == (MIDDLE, MIDDLE) {
                INSIDE
            } else {
                [255 - x as u8 * 20, 120 + y as u8 * 15, 10, 255]
            }
        })
        .collect();
    Rgba8Image {
        width: SIDE,
        height: SIDE,
        data,
    }
}

pub fn assets() -> MemoryAssets {
    let texels = |at: u32| [at % 41 * 6, at / 41 * 6, at % 7 * 30, 255 - at % 90].map(|value| value as u8);
    let large = Rgba8Image {
        width: 200,
        height: 200,
        data: (0..200 * 200).flat_map(texels).collect(),
    };
    MemoryAssets::default().with("frame", framed()).with("large", large)
}

fn sliced(key: &str, rect: Rect, slice: NineSlice, sampling: Sampling) -> Command {
    let source = if slice.size == [9, 9] { "frame" } else { "large" };
    let op = Op::Image {
        rect,
        source: source.to_owned(),
        fit: MediaFit::Sliced(slice),
        tint: Color::white(),
        sampling,
    };
    Command::new(NodeKey::new(key), Part::Content, None, op)
}

const FRAME: NineSlice = NineSlice::new(9, 9, 4);

/// One frame at 10, 10, 100 pixels wide and 60 high.
pub fn plain() -> DisplayList {
    let rect = Rect::new(10.0, 10.0, 100.0, 60.0);
    DisplayList::from_iter([sliced("plain", rect, FRAME, Sampling::Linear)])
}

/// What `plain` must show whatever the renderer: the borders as they are in the picture, one color inside.
pub fn check_plain(frame: &Frame) {
    let source = framed();
    let texel = |x: u32, y: u32| {
        let at = ((y * SIDE + x) * 4) as usize;
        <[u8; 4]>::try_from(source.data.get(at..at + 4).expect("a texel")).expect("four channels")
    };
    let cut = |at: u32, length: u32| match at {
        at if at < 4 => at,
        at if at >= length - 4 => SIDE - (length - at),
        _ => MIDDLE,
    };
    for y in 0..60 {
        for x in 0..100 {
            let drawn = frame.pixel(10 + x, 10 + y).expect("a pixel inside");
            let wanted = texel(cut(x, 100), cut(y, 60));
            let apart = drawn.iter().zip(wanted).map(|(a, b)| a.abs_diff(b)).max();
            assert!(apart <= Some(1), "{x},{y}: {drawn:?}, not {wanted:?}");
        }
    }
}

/// Frames of other sizes: twice as large, smaller than their borders, nearest texels, a large picture drawn shrunk
/// and one between pixels.
pub fn several() -> DisplayList {
    let large = NineSlice {
        size: [100, 100],
        borders: [10, 20, 5, 12],
        ..NineSlice::new(100, 100, 0)
    };
    let linear = Sampling::Linear;
    DisplayList::from_iter([
        sliced("twice", Rect::new(4.0, 4.0, 60.0, 40.0), FRAME.scaled(2.0), linear),
        sliced("odd", Rect::new(70.0, 4.0, 61.0, 41.0), FRAME.scaled(1.5), linear),
        sliced("small", Rect::new(140.0, 4.0, 30.0, 5.0), FRAME, linear),
        sliced(
            "nearest",
            Rect::new(4.0, 50.0, 70.0, 30.0),
            FRAME.scaled(3.0),
            Sampling::Nearest,
        ),
        sliced("large", Rect::new(80.0, 50.0, 140.0, 50.0), large, linear),
        sliced(
            "quarter",
            Rect::new(80.0, 105.0, 100.0, 40.0),
            large.scaled(0.5),
            linear,
        ),
        sliced("between", Rect::new(4.3, 90.6, 60.5, 44.2), FRAME.scaled(1.25), linear),
    ])
}
