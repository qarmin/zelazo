//! Polylines through the harness: natural size, literal and theme colors, damage when a point moves, NaN reported.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Code, LayoutStyle, Style, Token};
use zelazo_test::{DamageKind, Harness};

struct Plot {
    peak: f32,
}

impl App for Plot {
    type Msg = f32;

    fn update(&mut self, peak: f32) -> Task<f32> {
        self.peak = peak;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .child(
                Element::polyline("series", vec![[0.0, 50.0], [40.0, self.peak], [80.0, 50.0]], 2.0).style(Style {
                    foreground: Some(Token::new("#00e5ff")),
                    ..Style::default()
                }),
            )
            .child(Element::polyline("dot", vec![[5.0, 5.0]], 6.0))
    }
}

#[test]
fn a_polyline_takes_its_natural_size_draws_its_color_and_damages_only_its_box() {
    let mut h = Harness::new(Plot { peak: 10.0 }).size(200, 100);
    let series = h.rect("series").unwrap();
    assert_eq!(
        (series.width, series.height),
        (81.0, 51.0),
        "the points plus half the width"
    );
    let frame = h.frame().unwrap();
    let on_line = frame.pixel(series.x as u32 + 40, series.y as u32 + 10);
    assert_eq!(on_line, Some([0, 229, 255, 255]), "the peak, in the literal color");
    let stats = h.stats().unwrap();
    assert_eq!(stats.scene.polylines, 2);
    h.take_damage().unwrap();

    h.send(30.0);
    let (kind, regions) = h.take_damage().unwrap();
    assert_eq!(kind, DamageKind::Regions);
    assert!(
        regions
            .iter()
            .all(|r| r.x >= series.x - 2.0 && r.right() <= series.right() + 2.0),
        "{regions:?}"
    );
    h.assert_clean();
}

#[test]
fn a_point_that_is_not_a_number_is_reported() {
    let mut h = Harness::new(Plot { peak: f32::NAN }).size(200, 100);
    assert!(h.diagnostics().unwrap().has(Code::NonFiniteNumber));
}
