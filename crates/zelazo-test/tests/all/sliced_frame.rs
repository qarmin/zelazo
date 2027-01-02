//! `sliced_frame`: a box framed by a picture whose corners keep their size.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::NineSlice;
use zelazo_scene::{MemoryAssets, Rgba8Image};
use zelazo_test::Harness;
use zelazo_widgets::{column, label, sliced_frame};

const PICTURE: &str = "frame";
const SLICE: NineSlice = NineSlice::new(16, 16, 6);

#[derive(Default)]
struct Framed {
    presses: u32,
}

impl App for Framed {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.presses += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let inside = label("inside", format!("Pressed {} times", self.presses));
        let panel = sliced_frame("panel", PICTURE, SLICE, [inside])
            .width(200.0)
            .height(80.0)
            .on_press(());
        column(cx, "page", Space::Xs, [panel])
    }
}

/// Red on the outer 6 pixels, green within.
fn picture() -> Rgba8Image {
    let data = (0..256_u32)
        .flat_map(|at| {
            let is_inside = |place: u32| (6..10).contains(&place);
            if is_inside(at % 16) && is_inside(at / 16) {
                [0, 200, 0, 255]
            } else {
                [200, 0, 0, 255]
            }
        })
        .collect();
    Rgba8Image {
        width: 16,
        height: 16,
        data,
    }
}

fn harness() -> Harness<Framed> {
    Harness::new(Framed::default()).assets(MemoryAssets::default().with(PICTURE, picture()))
}

#[test]
fn what_is_inside_lies_within_the_borders_and_the_frame_hears_a_press() {
    let mut h = harness();
    let (panel, inside) = (h.rect("panel").expect("laid out"), h.rect("inside").expect("laid out"));
    assert_eq!((inside.x - panel.x, inside.y - panel.y), (6.0, 6.0));
    assert!(inside.right() <= panel.right() - 6.0);
    h.click("panel").expect("pressed");
    assert_eq!(h.text("inside").expect("a text"), "Pressed 1 times");
}

#[test]
fn the_borders_grow_with_the_display() {
    for (scale, wide) in [(1.0, 6), (1.5, 9), (2.0, 12)] {
        let mut h = harness().scale(scale);
        let panel = h.rect("panel").expect("laid out");
        let frame = h.frame().expect("drawn");
        let at = |units: f32| (units * scale) as u32;
        let row = at(panel.bottom() - 10.0);
        let red = (at(panel.x)..at(panel.right() - 10.0))
            .take_while(|x| frame.pixel(*x, row).is_some_and(|[red, green, ..]| red > green))
            .count();
        assert_eq!(red, wide, "at {scale}");
    }
}
