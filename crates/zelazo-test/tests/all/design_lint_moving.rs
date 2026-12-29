//! Texts that are hard to read for a time or on purpose: in the middle of a transition, and faded by an opacity.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Effects, LayoutStyle, Size, Style};
use zelazo_test::{DesignLint, DesignRules, Harness, LintLevel};

/// A button whose ground and letters trade colors, which are the same half way.
struct Page {
    lit: bool,
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.lit = !self.lit;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let (ground, ink) = if self.lit {
            ("#ffffff", "#000000")
        } else {
            ("#000000", "#ffffff")
        };
        let moving = |fill: Option<&str>, ink: Option<&str>| Style {
            fill: fill.map(Into::into),
            foreground: ink.map(Into::into),
            effects: Effects {
                motion: Some("motion.quick".into()),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        };
        let words = Element::text("words", "Readable at both ends").style(moving(None, Some(ink)));
        let button = Element::container("button")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(40.0),
                },
                ..LayoutStyle::default()
            })
            .style(moving(Some(ground), None))
            .on_press(())
            .child(words);
        Element::container("root").child(button)
    }
}

#[test]
fn a_color_on_its_way_is_no_fault() {
    let rules = DesignRules::desktop();
    let mut h = Harness::new(Page { lit: false }).size(300, 100);
    let faint = |h: &mut Harness<Page>| {
        let lints = h.design_lints(&rules).expect("looked at");
        lints
            .into_iter()
            .filter(|lint| matches!(lint, DesignLint::LowContrast { .. }))
            .count()
    };
    assert_eq!(faint(&mut h), 0);
    h.click("button").expect("pressed");
    h.tree().expect("drawn");
    let mut moving = 0;
    while h.next_animation_ms().is_some() {
        assert_eq!(faint(&mut h), 0, "after {moving} frames");
        h.clock().advance(20);
        moving += 1;
        h.tree().expect("drawn");
    }
    assert!(moving > 3, "it took {moving} frames");
    assert_eq!(faint(&mut h), 0);
}

struct Faded(u8);

fn filled(color: &str) -> Style {
    Style {
        fill: Some(color.into()),
        ..Style::default()
    }
}

impl App for Faded {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let text = |key: &str, ink: &str| {
            Element::text(key.to_owned(), "Not in use").style(Style {
                foreground: Some(ink.to_owned().into()),
                ..Style::default()
            })
        };
        let panel = Element::container("panel")
            .style(Style {
                effects: Effects {
                    opacity: Some(self.0),
                    ..Effects::default()
                }
                .into(),
                ..Style::default()
            })
            .with_children([text("white", "#ffffff"), text("grey", "#303030")])
            .child(
                Element::container("light")
                    .style(filled("#ffffff"))
                    .child(text("black", "#000000")),
            );
        Element::container("root").style(filled("#000000")).child(panel)
    }
}

#[test]
fn a_text_faint_only_by_an_opacity_is_advice_that_names_the_faded_node() {
    let lints = |opacity| {
        let lints = Harness::new(Faded(opacity)).size(300, 100);
        let mut lints = { lints }
            .design_lints(&DesignRules::desktop().with_advice())
            .expect("looked at");
        lints.retain(|lint| matches!(lint, DesignLint::LowContrast { .. }));
        lints
            .iter()
            .map(|lint| (lint.key().to_owned(), lint.level(), lint.to_string()))
            .collect::<Vec<_>>()
    };
    let grey = |lints: &[(String, LintLevel, String)]| {
        lints
            .iter()
            .any(|(key, level, _)| key == "grey" && *level == LintLevel::Fault)
    };
    let solid = lints(100);
    assert!(solid.len() == 1 && grey(&solid), "{solid:?}");
    let faded = lints(30);
    assert!(
        faded.len() == 3 && grey(&faded),
        "grey is hard to read either way: {faded:?}"
    );
    for text in ["white", "black"] {
        let (_, level, told) = faded.iter().find(|(key, ..)| key == text).expect("told of");
        assert_eq!(*level, LintLevel::Advice, "{told}");
        assert!(told.ends_with("because of the opacity of panel"), "{told}");
    }
}
