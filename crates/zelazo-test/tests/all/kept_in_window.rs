//! A popup opened near an edge of the window (`Element::kept_in_window`) is moved inside it, with what is in it.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, Layer, LayoutStyle, Position, Size};
use zelazo_test::Harness;

struct Popup {
    top: f32,
    kept: bool,
}

fn at(left: f32, top: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(left),
            top: Some(top),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Popup {
    type Msg = f32;

    fn update(&mut self, top: f32) -> Task<f32> {
        self.top = top;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let popup = Element::container("popup")
            .layout(at(20.0, self.top, 100.0, 120.0))
            .layer(Layer::Popup)
            .child(Element::container("row").layout(at(0.0, 10.0, 100.0, 20.0)));
        let popup = if self.kept { popup.kept_in_window() } else { popup };
        Element::container("root").child(
            Element::container("panel")
                .layout(at(0.0, 100.0, 300.0, 100.0))
                .child(popup),
        )
    }
}

fn top_of(ui: &mut Harness<Popup>, key: &str) -> f32 {
    ui.rect(key).map_or(f32::NAN, |rect| rect.y)
}

#[test]
fn a_popup_past_an_edge_moves_inside_the_window_with_its_rows() {
    let mut loose = Harness::new(Popup { top: 50.0, kept: false }).size(320, 240);
    assert_eq!(
        top_of(&mut loose, "popup"),
        150.0,
        "without it the popup hangs out of the window"
    );

    let mut ui = Harness::new(Popup { top: 50.0, kept: true }).size(320, 240);
    assert_eq!(top_of(&mut ui, "popup"), 120.0, "its bottom on the window's");
    assert_eq!(top_of(&mut ui, "row"), 130.0);
    ui.send(-150.0);
    assert_eq!(top_of(&mut ui, "popup"), 0.0, "its top on the window's");
    ui.send(10.0);
    assert_eq!(top_of(&mut ui, "popup"), 110.0, "inside, it stays where it is");
    ui.assert_clean();
}
