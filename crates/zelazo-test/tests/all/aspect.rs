//! `LayoutStyle::aspect_ratio`: a side left `Auto` follows the other, so a camera's box keeps the picture's shape and
//! what fills it covers the picture exactly; a line in fractions of the box (`Polyline::in_box`) marks the same spot of
//! the picture at any size.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, Edges, FlexDirection, LayoutStyle, Polyline, Position, Size, Style, Token};
use zelazo_test::Harness;
use zelazo_video::{Showing, VideoFrame, Videos};

struct Tiles {
    ratio: f32,
}

fn sized(width: Dimension, height: Dimension, ratio: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size { width, height },
        aspect_ratio: Some(ratio),
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

impl App for Tiles {
    type Msg = f32;

    fn update(&mut self, ratio: f32) -> Task<f32> {
        self.ratio = ratio;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let picture = Element::container("picture")
            .layout(sized(Dimension::Percent(100.0), Dimension::Auto, self.ratio))
            .child(Element::video("camera", "camera").layout(LayoutStyle {
                grow: 1.0,
                ..LayoutStyle::default()
            }));
        let column = Element::container("column")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(400.0),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .child(picture);
        let thumb = Element::container("thumb").layout(sized(Dimension::Auto, Dimension::Px(90.0), self.ratio));
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .child(column)
            .child(thumb)
    }
}

fn size(h: &mut Harness<Tiles>, key: &str) -> (f32, f32) {
    let rect = h.rect(key).expect("laid out");
    (rect.width, rect.height)
}

#[test]
fn a_box_with_an_aspect_ratio_takes_its_other_side_from_the_one_it_is_given() {
    let videos = Videos::new();
    videos.publish("camera", VideoFrame::rgba(16, 9, vec![0; 16 * 9 * 4]).unwrap());
    let mut h = Harness::new(Tiles { ratio: 16.0 / 9.0 })
        .size(640, 400)
        .videos(videos.clone());
    assert_eq!(
        size(&mut h, "picture"),
        (400.0, 225.0),
        "the height from the column's width"
    );
    assert_eq!(
        size(&mut h, "camera"),
        (400.0, 225.0),
        "the video fills the picture's shape"
    );
    assert_eq!(size(&mut h, "thumb"), (160.0, 90.0), "the width from a fixed height");
    h.frame().unwrap();
    assert_eq!(
        videos.showing("camera"),
        Showing::Visible {
            width: 400,
            height: 225
        }
    );

    h.send(4.0 / 3.0);
    assert_eq!(
        size(&mut h, "picture"),
        (400.0, 300.0),
        "a new ratio lays the box out again"
    );
    assert_eq!(size(&mut h, "camera"), (400.0, 300.0));
    h.assert_clean();
}

#[test]
fn an_aspect_ratio_keeps_its_name_in_json_and_is_left_out_when_none() {
    let style = LayoutStyle {
        aspect_ratio: Some(1.5),
        ..LayoutStyle::default()
    };
    let json = serde_json::to_string(&style).unwrap();
    assert_eq!(json, r#"{"aspect_ratio":1.5}"#);
    assert_eq!(serde_json::from_str::<LayoutStyle>(&json).unwrap(), style);
    assert_eq!(serde_json::to_string(&LayoutStyle::default()).unwrap(), "{}");
    assert!(
        !LayoutStyle {
            aspect_ratio: Some(f32::NAN),
            ..LayoutStyle::default()
        }
        .is_finite()
    );
}

/// A camera box as wide as the window at 16:9 with a cross over its middle, in fractions of the box.
struct Marked;

impl App for Marked {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let mark = |key: &str, points: Vec<[f32; 2]>| {
            Element::line(key.to_owned(), Polyline::new(points, 2.0).butt().in_box())
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Some(0.0),
                        right: Some(0.0),
                        bottom: Some(0.0),
                        left: Some(0.0),
                    },
                    ..LayoutStyle::default()
                })
                .style(Style {
                    foreground: Some(Token::new("#ff0000")),
                    ..Style::default()
                })
        };
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .child(
                Element::container("picture")
                    .layout(sized(Dimension::Percent(100.0), Dimension::Auto, 16.0 / 9.0))
                    .child(mark("across", vec![[0.0, 0.5], [1.0, 0.5]]))
                    .child(mark("down", vec![[0.5, 0.0], [0.5, 1.0]])),
            )
    }
}

#[test]
fn a_mark_in_fractions_of_its_box_stays_on_the_same_spot_of_the_picture_at_any_size() {
    let mut h = Harness::new(Marked).size(400, 300);
    let points = |h: &mut Harness<Marked>, key: &str| {
        let tree = h.tree().expect("a tree");
        tree.nodes
            .iter()
            .find(|node| node.key.as_str() == key)
            .and_then(|node| node.points.clone())
            .expect("a line")
    };
    assert_eq!(points(&mut h, "down"), vec![[200.0, 0.0], [200.0, 225.0]]);
    assert_eq!(points(&mut h, "across"), vec![[0.0, 112.5], [400.0, 112.5]]);
    let frame = h.frame().expect("a frame");
    assert_eq!(
        frame.pixel(200, 50),
        Some([255, 0, 0, 255]),
        "the line drawn down the middle"
    );
    assert_ne!(frame.pixel(150, 50), Some([255, 0, 0, 255]));

    h.resize(800, 600);
    assert_eq!(points(&mut h, "down"), vec![[400.0, 0.0], [400.0, 450.0]]);
    let frame = h.frame().expect("a frame");
    assert_eq!(
        frame.pixel(400, 400),
        Some([255, 0, 0, 255]),
        "the line followed the box"
    );
    assert_ne!(frame.pixel(200, 50), Some([255, 0, 0, 255]), "and left its old place");
    h.assert_clean();

    let json = serde_json::to_string(&Polyline::new(vec![[0.5, 0.0]], 1.0).in_box()).expect("json");
    assert_eq!(json, r#"{"points":[[0.5,0.0]],"width":1.0,"points_in":"box"}"#);
}
