use std::sync::Arc;

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, LayoutStyle, MediaFit, NineSlice, Size, Style, Token};
use zelazo_scene::{Assets, MemoryAssets, Rgba8Image};
use zelazo_svg::{Fit, Ink, Svg, SvgAssets, SvgError, SvgSource};
use zelazo_test::Harness;

/// Twice as wide as high: a red bar over the left half, nothing on the right.
const BAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10" viewBox="0 0 20 10">
<rect x="0" y="0" width="10" height="10" fill="#ff0000"/></svg>"##;
const DISC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">
<circle cx="12" cy="12" r="12" fill="#00ff00" fill-opacity="0.5"/></svg>"##;

fn pixel(image: &Rgba8Image, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    let bytes = image.data.get(at..at + 4).expect("a pixel inside the image");
    <[u8; 4]>::try_from(bytes).expect("four bytes")
}

#[test]
fn a_drawing_is_made_in_the_size_asked_for_as_a_mask_or_in_its_colors() {
    let bar = Svg::parse(BAR).unwrap();
    assert_eq!(bar.size(), (20.0, 10.0));
    let colors = bar.render(40, 20, Fit::Contain, Ink::Colors).unwrap();
    assert!(colors.is_consistent());
    assert_eq!(
        (pixel(&colors, 0, 0), pixel(&colors, 19, 19)),
        ([255, 0, 0, 255], [255, 0, 0, 255])
    );
    assert_eq!(pixel(&colors, 20, 10)[3], 0, "the right half is empty");
    let mask = bar.render(40, 20, Fit::Contain, Ink::Mask).unwrap();
    assert_eq!(
        (pixel(&mask, 5, 5), pixel(&mask, 30, 5)),
        ([255; 4], [255, 255, 255, 0])
    );
    // In a square box it keeps its shape, in the middle: 40x20 between rows 10 and 30.
    let contained = bar.render(40, 40, Fit::Contain, Ink::Mask).unwrap();
    assert_eq!(
        [
            pixel(&contained, 5, 9)[3],
            pixel(&contained, 5, 10)[3],
            pixel(&contained, 5, 29)[3],
            pixel(&contained, 5, 30)[3]
        ],
        [0, 255, 255, 0]
    );
    let stretched = bar.render(40, 40, Fit::Stretch, Ink::Mask).unwrap();
    assert_eq!(
        (
            pixel(&stretched, 5, 0)[3],
            pixel(&stretched, 19, 39)[3],
            pixel(&stretched, 20, 39)[3]
        ),
        (255, 255, 0)
    );
    // Half transparent green stays half transparent, with the whole color: straight alpha.
    let disc = Svg::parse(DISC)
        .unwrap()
        .render(24, 24, Fit::Contain, Ink::Colors)
        .unwrap();
    let centre = pixel(&disc, 12, 12);
    assert!(
        centre[1] >= 254 && centre[3].abs_diff(128) <= 1 && centre[0] == 0,
        "{centre:?}"
    );
    assert_eq!(pixel(&disc, 0, 0)[3], 0);
    // A quarter turn about the middle of the box: the left half of the bar becomes the top half of a column.
    let turned = bar.render_turned(40, 40, Fit::Contain, Ink::Mask, 90).unwrap();
    assert_eq!(
        [
            pixel(&turned, 9, 5)[3],
            pixel(&turned, 15, 5)[3],
            pixel(&turned, 25, 5)[3],
            pixel(&turned, 30, 5)[3],
            pixel(&turned, 15, 25)[3]
        ],
        [0, 255, 255, 0, 0]
    );
    assert_eq!(bar.render_turned(40, 40, Fit::Contain, Ink::Mask, 360), Ok(contained));
    assert_eq!(bar.render(0, 10, Fit::Contain, Ink::Mask), Err(SvgError::Size(0, 10)));
    assert!(matches!(Svg::parse(b"<svg"), Err(SvgError::Parse(_))));
}

#[test]
fn a_source_names_a_file_a_size_and_how_it_is_drawn() {
    let plain = SvgSource::new("gear", 24, 32);
    assert_eq!(plain.to_string(), "gear@24x32");
    let all = SvgSource::new("brand/logo", 120, 40).colors().stretched();
    assert_eq!(all.to_string(), "brand/logo@120x40#colors#stretch");
    let turned = SvgSource::new("arrow", 32, 32).turned(495);
    assert_eq!(turned.to_string(), "arrow@32x32#turn=135");
    let whole = SvgSource::new("arrow", 32, 32).turned(45).whole();
    assert_eq!(whole.to_string(), "arrow@32x32#turn=45#whole");
    assert_eq!((turned.picture_size(), whole.picture_size()), ((32, 32), (46, 46)));
    for source in [plain, all, turned, whole] {
        assert_eq!(source.to_string().parse::<SvgSource>(), Ok(source));
    }
    for wrong in [
        "gear",
        "gear@24",
        "gear@24x",
        "@24x24",
        "gear@24x24#blue",
        "gear@24x24#turn=360",
        "gear@24x24#turn=left",
        "gear@-1x4",
        "photo.png",
    ] {
        assert!(wrong.parse::<SvgSource>().is_err(), "{wrong}");
    }
}

#[test]
fn assets_draw_each_size_once_and_hand_other_sources_on() {
    let photo = Rgba8Image {
        width: 1,
        height: 1,
        data: vec![1, 2, 3, 255],
    };
    let assets = SvgAssets::new()
        .with("bar", BAR)
        .unwrap()
        .or(MemoryAssets::default().with("photo.png", photo.clone()));
    assert_eq!(assets.size("bar"), Some((20.0, 10.0)));
    let first = assets.image("bar@40x20").unwrap();
    assert_eq!((first.width, first.height), (40, 20));
    assert!(Arc::ptr_eq(&first, &assets.image("bar@40x20").unwrap()), "kept");
    assert_eq!(assets.image("bar@20x10").unwrap().width, 20);
    assert_eq!(assets.image("photo.png").as_deref(), Some(&photo));
    assert!(assets.image("gear@24x24").is_none() && assets.image("bar@0x0").is_none());
    assert!(assets.canvas("photo.png").is_some());
}

#[test]
fn a_file_added_lazily_draws_like_one_parsed_at_once_and_a_broken_one_draws_nothing() {
    let lazy = SvgAssets::new();
    lazy.add_lazily("bar", BAR);
    lazy.add_lazily("broken", b"<svg");
    let eager = SvgAssets::new().with("bar", BAR).unwrap();
    assert_eq!(lazy.size("bar"), eager.size("bar"));
    assert_eq!(lazy.image("bar@40x20"), eager.image("bar@40x20"));
    assert_eq!(lazy.size("broken"), None);
    assert!(lazy.image("broken@10x10").is_none());
}

#[test]
fn a_file_added_only_if_missing_keeps_the_one_there_and_its_drawn_pictures() {
    let assets = SvgAssets::new();
    let files = assets.files();
    assert!(files.add_lazily_if_missing("bar", BAR));
    let drawn = assets.image("bar@40x20").unwrap();
    assert!(!files.add_lazily_if_missing("bar", DISC));
    assert!(Arc::ptr_eq(&drawn, &assets.image("bar@40x20").unwrap()));
    assert_eq!(assets.size("bar"), Some((20.0, 10.0)));
}

struct Icon;

impl App for Icon {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let icon = |key: &'static str, source: SvgSource, tint: Option<&'static str>| {
            Element::image(key, source)
                .named(key)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(40.0),
                        height: Dimension::Px(20.0),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    foreground: tint.map(Token::new),
                    ..Style::default()
                })
        };
        let colored = Element::container("colored")
            .style(Style {
                foreground: Some(Token::new("#00c000")),
                ..Style::default()
            })
            .child(icon("inherited", SvgSource::new("bar", 40, 20), None));
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .child(icon("tinted", SvgSource::new("bar", 40, 20), Some("#0080ff")))
            .child(icon("own", SvgSource::new("bar", 40, 20).colors(), None))
            .child(colored)
    }
}

#[test]
fn an_icon_in_a_window_takes_the_foreground_of_its_node_or_of_its_place_or_keeps_its_own_colors() {
    let assets = SvgAssets::new().with("bar", BAR).unwrap();
    let mut h = Harness::new(Icon).size(120, 40).assets(assets);
    let frame = h.frame().unwrap();
    assert_eq!(
        frame.pixel(5, 5),
        Some([0, 128, 255, 255]),
        "the mask in the foreground color"
    );
    assert_eq!(frame.pixel(45, 5), Some([255, 0, 0, 255]), "the colors of the file");
    assert_eq!(frame.pixel(85, 5), Some([0, 192, 0, 255]), "the text color around it");
    assert_eq!(
        frame.pixel(30, 5),
        frame.pixel(110, 30),
        "the empty half shows the background"
    );
    h.assert_clean();
}

#[test]
fn at_a_fractional_scale_an_icon_is_drawn_at_the_size_the_display_shows_it() {
    let assets = SvgAssets::new().with("bar", BAR).unwrap();
    let mut h = Harness::new(Icon).scale(1.5).size(180, 60).assets(assets);
    let (list, _) = h.display_list().unwrap();
    let sources: Vec<&str> = list
        .commands
        .iter()
        .filter_map(|command| match &command.op {
            zelazo_scene::Op::Image { source, .. } => Some(source.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sources, ["bar@60x30", "bar@60x30#colors", "bar@60x30"]);
    let frame = h.frame().unwrap();
    assert_eq!(
        (frame.pixel(29, 5), frame.pixel(30, 5)),
        (Some([0, 128, 255, 255]), frame.pixel(170, 50)),
        "the edge of the bar is sharp, not a stretched bitmap's blend"
    );
    h.assert_clean();
}

#[test]
fn a_whole_turn_grows_the_picture_so_no_corner_of_the_box_is_cut() {
    let square = Svg::parse(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
<rect x="0" y="0" width="10" height="10" fill="#ff0000"/></svg>"##,
    )
    .unwrap();
    let picture = |width, height, degrees| {
        SvgSource::new("square", width, height)
            .turned(degrees)
            .whole()
            .picture_size()
    };
    assert_eq!(picture(20, 20, 90), (20, 20));
    assert_eq!(picture(20, 10, 90), (20, 20));
    assert_eq!(picture(20, 20, 45), (30, 30));
    let cut = square.render_turned(20, 20, Fit::Contain, Ink::Mask, 45).unwrap();
    let whole = square.render_turned_whole(20, 20, Fit::Contain, Ink::Mask, 45).unwrap();
    assert_eq!((whole.width, whole.height), (30, 30));
    let covered = |image: &Rgba8Image| image.data.chunks(4).map(|pixel| u32::from(pixel[3])).sum::<u32>() / 255;
    assert!(
        covered(&cut) < 380,
        "the corners of a turned square leave the box: {}",
        covered(&cut)
    );
    assert!(
        covered(&whole).abs_diff(400) <= 2,
        "all of the 20 by 20 square: {}",
        covered(&whole)
    );
    assert!(
        pixel(&whole, 15, 1)[3] > 100 && pixel(&whole, 15, 2)[3] == 255,
        "the top corner"
    );
    assert_eq!(pixel(&whole, 1, 1)[3], 0);
    assert_eq!(
        square.render_turned_whole(20, 20, Fit::Contain, Ink::Mask, 0),
        square.render(20, 20, Fit::Contain, Ink::Mask)
    );
}

#[test]
fn a_fractional_size_is_kept_and_a_file_of_another_format_is_not_an_svg() {
    let half = Svg::parse(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20.5" height="7.25"/>"#).unwrap();
    assert_eq!(half.size(), (20.5, 7.25));
    assert!(matches!(Svg::parse(b"\x89PNG\r\n\x1a\n"), Err(SvgError::Parse(_))));
}

#[test]
fn a_file_added_through_the_shared_files_after_the_assets_went_to_the_window_is_drawn() {
    let assets = SvgAssets::new();
    let files = assets.files();
    assert!(assets.image("bar@40x20").is_none());
    std::thread::spawn(move || files.add_lazily("bar", BAR.to_vec()))
        .join()
        .unwrap();
    assert_eq!(assets.size("bar"), Some((20.0, 10.0)));
    assert_eq!(assets.image("bar@40x20").unwrap().width, 40);
    assert_eq!(assets.names(), ["bar"]);
    let second = SvgAssets::from(assets.files());
    assert_eq!(second.image("bar@40x20"), assets.image("bar@40x20"));
}

#[derive(Default)]
struct Icons {
    as_text: bool,
}

impl App for Icons {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let source = SvgSource::new("disc", 24, 24);
        let icon = if self.as_text {
            Element::image("icon", source.to_string())
        } else {
            Element::image("icon", source)
        };
        let side = Dimension::Px(24.0);
        Element::container("root").child(icon.named("Disc").layout(LayoutStyle {
            size: Size {
                width: side,
                height: side,
            },
            ..LayoutStyle::default()
        }))
    }
}

#[test]
fn a_mask_named_by_its_text_stays_white_and_is_reported() {
    let codes = |as_text| {
        let mut h = Harness::new(Icons { as_text })
            .size(60, 60)
            .assets(SvgAssets::new().with("disc", DISC).expect("a drawing"));
        let found = h.diagnostics().expect("a frame");
        found.iter().map(|found| found.code).collect::<Vec<_>>()
    };
    assert_eq!(codes(true), [zelazo_ir::Code::UntintedMask]);
    assert_eq!(codes(false), []);
}

#[test]
fn a_drawing_cut_along_its_borders_keeps_their_width_at_the_scale_of_the_display() {
    struct Framed;

    impl App for Framed {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, _: &ViewCx) -> Element<()> {
            let slice = NineSlice::new(20, 10, 0).borders([0, 0, 0, 10]);
            Element::image("bar", SvgSource::new("bar", 20, 10).colors())
                .width(80.0)
                .height(20.0)
                .style(Style::default().fit(MediaFit::Sliced(slice)))
        }
    }

    for scale in [1.0, 1.5, 2.0] {
        let assets = SvgAssets::new().with("bar", BAR).unwrap();
        let mut h = Harness::new(Framed).scale(scale).assets(assets);
        let frame = h.frame().unwrap();
        let red = (0..150)
            .take_while(|x| frame.pixel(*x, 5) == Some([255, 0, 0, 255]))
            .count();
        assert_eq!(red, (10.0 * scale) as usize, "at {scale}");
    }
}
