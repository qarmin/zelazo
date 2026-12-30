//! The checks of a screen for what a picture hides: small touch targets, hidden work, text hard to read, oversized pictures.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style};
use zelazo_scene::{MemoryAssets, Rgba8Image};
use zelazo_test::{DesignLint, DesignRules, Harness, TEXT_CONTRAST};
use zelazo_theme::TextScale;
use zelazo_widgets::{Span, button, column, heading, label, selectable_text};

/// Texts of one ink each on a white or a gradient ground.
struct Inks(Vec<Ink>);

struct Ink {
    key: &'static str,
    ink: &'static str,
    large: bool,
    on_gradient: bool,
}

fn ink(key: &'static str, ink: &'static str) -> Ink {
    Ink {
        key,
        ink,
        large: false,
        on_gradient: false,
    }
}

fn sized(width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Inks {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let texts = self.0.iter().map(|ink| {
            let text = if ink.large {
                heading(ink.key, "Some words")
            } else {
                label(ink.key, "Some words")
            };
            let text = text.map_node(|mut node| {
                node.style.foreground = Some(ink.ink.into());
                node
            });
            let ground = Element::container(format!("{}-ground", ink.key)).layout(sized(200.0, 40.0));
            if ink.on_gradient {
                let shade =
                    Element::gradient(format!("{}-shade", ink.key), "#000000", "#ffffff", false).layout(LayoutStyle {
                        position: zelazo_ir::Position::Absolute,
                        ..sized(200.0, 40.0)
                    });
                ground.child(shade).child(text)
            } else {
                ground
                    .style(Style {
                        fill: Some("#ffffff".into()),
                        ..Style::default()
                    })
                    .child(text)
            }
        });
        column(cx, "root", Space::Md, texts)
    }
}

/// The heading of the theme is 20 units, large text from 24.
const LARGER: f32 = 1.25;

fn faint(inks: Vec<Ink>, text_scale: f32) -> Vec<(String, f64)> {
    let rules = DesignRules::phone().with_contrast(TEXT_CONTRAST);
    let mut h = Harness::new(Inks(inks)).size(300, 300);
    h.set_text_scale(TextScale::new(text_scale).expect("a finite scale"));
    let lints = h.design_lints(&rules).expect("the lints");
    lints
        .into_iter()
        .filter_map(|lint| match lint {
            DesignLint::LowContrast { key, ratio, .. } => Some((key, ratio)),
            _ => None,
        })
        .collect()
}

#[test]
fn text_too_close_to_what_is_under_it_is_reported_with_its_contrast() {
    // The veil is black, but nearly transparent.
    let inks = vec![ink("dark", "#202020"), ink("grey", "#999999"), ink("veil", "#00000060")];
    let found = faint(inks, 1.0);
    let keys: Vec<&str> = found.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys, ["grey", "veil"]);
    assert!((found[0].1 - 2.85).abs() < 0.05, "{found:?}");
}

#[test]
fn large_text_may_be_fainter_and_text_over_a_gradient_is_not_judged() {
    let large = Ink {
        large: true,
        ..ink("large", "#888888")
    };
    let shaded = Ink {
        on_gradient: true,
        ..ink("shaded", "#808080")
    };
    assert_eq!(faint(vec![large, shaded], LARGER), []);
    assert_eq!(faint(vec![ink("small", "#888888")], LARGER).len(), 1);
}

struct Buttons {
    disabled: bool,
}

impl App for Buttons {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "ok", "OK").disabled(self.disabled).on_press(())],
        )
    }
}

#[test]
fn a_small_button_is_reported_for_a_phone_and_a_disabled_one_never_for_its_faint_text() {
    let mut h = Harness::new(Buttons { disabled: false }).size(300, 200);
    let lints = h.design_lints(&DesignRules::phone()).unwrap();
    assert!(
        matches!(lints.as_slice(), [DesignLint::SmallTouchTarget { key, .. }] if key == "ok"),
        "{lints:?}"
    );
    assert_eq!(h.design_lints(&DesignRules::desktop()).unwrap(), []);
    let mut h = Harness::new(Buttons { disabled: true }).size(300, 200);
    assert_eq!(h.design_lints(&DesignRules::desktop()).unwrap(), []);
}

const SPACER: &str = "spacer";

/// One picture of the source `photo`, drawn as large as each box asks.
struct Photos(Vec<(&'static str, f32)>);

impl App for Photos {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let boxes = self.0.iter().map(|&(key, side)| {
            let node = match key {
                SPACER => Element::container(key),
                _ => Element::image(key, "photo"),
            };
            node.layout(LayoutStyle {
                shrink: 0.0,
                ..sized(side, side)
            })
        });
        column(cx, "root", Space::Md, boxes)
    }
}

fn oversized(boxes: Vec<(&'static str, f32)>, scale: f32, rules: DesignRules) -> Vec<DesignLint> {
    let side = 1024_u32;
    let photo = Rgba8Image {
        width: side,
        height: side,
        data: vec![200; (side * side * 4) as usize],
    };
    Harness::new(Photos(boxes))
        .size(1200, 1200)
        .scale(scale)
        .assets(MemoryAssets::default().with("photo", photo))
        .design_lints(&rules)
        .expect("the lints")
}

#[test]
fn a_picture_far_larger_than_its_largest_box_is_reported_in_physical_pixels() {
    let desktop = DesignRules::desktop();
    let lints = oversized(vec![("small", 100.0), ("larger", 200.0)], 1.0, desktop);
    let expected = DesignLint::OversizedPicture {
        key: "larger".to_owned(),
        source: "photo".to_owned(),
        size: (1024, 1024),
        drawn: (200, 200),
        wasted: (1024 * 1024 - 200 * 200) * 4,
    };
    assert_eq!(lints, [expected]);
    assert_eq!(oversized(vec![("larger", 200.0)], 3.0, desktop), []);
    assert_eq!(oversized(vec![("small", 100.0), ("whole", 600.0)], 1.0, desktop), []);
    assert_eq!(
        oversized(vec![("small", 100.0)], 1.0, desktop.with_picture_waste(usize::MAX)),
        []
    );
}

#[test]
fn a_picture_out_of_sight_or_in_an_empty_box_is_not_judged() {
    let after = |spacer: f32| oversized(vec![(SPACER, spacer), ("below", 50.0)], 1.0, DesignRules::desktop());
    assert_eq!(after(1000.0).len(), 1);
    assert_eq!(after(1300.0), []);
    assert_eq!(oversized(vec![("empty", 0.0)], 1.0, DesignRules::desktop()), []);
}

struct Surfaces;

impl App for Surfaces {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let boxed = |key: &str| Element::container(key).layout(sized(100.0, 40.0));
        let parts = [
            boxed("released").on_pointer_up(()),
            boxed("pressed").on_press(()),
            boxed("beside").on_pointer_up(()).keeps_focus(),
            boxed("passed").on_pointer_up(()).skipped_by_tab(),
            boxed("canvas").on_drag(|_| ()),
        ];
        column(cx, "root", Space::Md, parts).child(selectable_text(cx, "said", &[Span::plain("Text")]))
    }
}

#[test]
fn a_stop_of_the_keyboard_that_only_the_pointer_works_is_told() {
    let mut h = Harness::new(Surfaces).size(300, 400);
    let only = |key: &str, dragged| DesignLint::PointerOnly {
        key: key.to_owned(),
        dragged,
    };
    assert_eq!(
        h.design_lints(&DesignRules::desktop()).unwrap(),
        [only("released", false)]
    );
    assert_eq!(
        h.design_lints(&DesignRules::desktop().with_advice()).unwrap(),
        [only("released", false), only("canvas", true)]
    );
}

#[test]
fn texts_of_one_pair_of_colors_are_one_fault() {
    let inks = vec![
        ink("title", "#dddddd"),
        ink("hours", "#dddddd"),
        ink("place", "#cceecc"),
    ];
    let rules = DesignRules::phone().with_contrast(TEXT_CONTRAST);
    let mut h = Harness::new(Inks(inks)).size(300, 300);
    let groups = h.grouped_design_lints(&rules).expect("the lints");
    let told: Vec<(&str, &[String])> = groups
        .iter()
        .filter(|group| matches!(group.lint, DesignLint::LowContrast { .. }))
        .map(|group| (group.lint.key(), group.also.as_slice()))
        .collect();
    assert_eq!(told, [("title", &["hours".to_owned()][..]), ("place", &[][..])]);
}
