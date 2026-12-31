//! Pictures and films drawn out of their shape or over more pixels than they have.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, MediaFit, Size, Style};
use zelazo_scene::{MemoryAssets, Rgba8Image};
use zelazo_test::{DesignLint, DesignRules, Harness};
use zelazo_video::VideoFrame;
use zelazo_widgets::column;

#[derive(Clone)]
struct Shown {
    film: bool,
    size: (f32, f32),
    style: Style,
}

fn picture(width: f32, height: f32) -> Shown {
    Shown {
        film: false,
        size: (width, height),
        style: Style::default(),
    }
}

impl App for Shown {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let node = if self.film {
            Element::video("shown", "photo")
        } else {
            Element::image("shown", "photo")
        };
        let node = node.style(self.style.clone()).layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(self.size.0),
                height: Dimension::Px(self.size.1),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        });
        column(cx, "root", Space::Md, [node])
    }
}

/// The lints of a picture of `pixels` shown so.
fn lints(shown: Shown, pixels: (u32, u32), scale: f32) -> Vec<DesignLint> {
    let data = vec![200; (pixels.0 * pixels.1 * 4) as usize];
    let film = VideoFrame::rgba(pixels.0, pixels.1, data.clone()).expect("a frame");
    let photo = Rgba8Image {
        width: pixels.0,
        height: pixels.1,
        data,
    };
    let assets = MemoryAssets::default().with("photo", photo).with_video("photo", film);
    Harness::new(shown)
        .size(900, 900)
        .scale(scale)
        .assets(assets)
        .design_lints(&DesignRules::desktop().with_advice())
        .expect("the lints")
}

fn stretched(size: (u32, u32), drawn: (u32, u32)) -> DesignLint {
    DesignLint::StretchedPicture {
        key: "shown".to_owned(),
        source: "photo".to_owned(),
        size,
        drawn,
    }
}

#[test]
fn a_picture_or_a_film_out_of_its_shape_is_told_of() {
    let wide = picture(200.0, 100.0);
    assert_eq!(
        lints(wide.clone(), (100, 100), 1.0),
        [stretched((100, 100), (200, 100))]
    );
    let film = Shown { film: true, ..wide };
    assert_eq!(lints(film, (100, 100), 1.0), [stretched((100, 100), (200, 100))]);
}

#[test]
fn a_picture_in_its_shape_or_a_pattern_meant_to_be_stretched_is_not() {
    for fit in [MediaFit::Contain, MediaFit::Cover] {
        let kept = Shown {
            style: Style::default().fit(fit),
            ..picture(180.0, 100.0)
        };
        assert_eq!(lints(kept, (100, 100), 1.0), []);
    }
    assert_eq!(lints(picture(150.0, 75.0), (200, 101), 1.0), [], "rounded");
    assert_eq!(lints(picture(20.0, 18.0), (100, 100), 1.0), [], "two pixels off");
    assert_eq!(lints(picture(800.0, 40.0), (1, 64), 1.0), [], "a shade");
}

#[test]
fn a_picture_with_too_few_pixels_is_told_of_in_physical_pixels() {
    let blurred = DesignLint::BlurredPicture {
        key: "shown".to_owned(),
        source: "photo".to_owned(),
        size: (50, 50),
        drawn: (120, 120),
    };
    assert_eq!(lints(picture(60.0, 60.0), (50, 50), 2.0), [blurred]);
    assert_eq!(lints(picture(60.0, 60.0), (50, 50), 1.0), []);
    let sharp = Shown {
        style: Style::default().pixelated(),
        ..picture(300.0, 300.0)
    };
    assert_eq!(lints(sharp, (50, 50), 1.0), []);
}
