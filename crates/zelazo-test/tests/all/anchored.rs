//! A box floating against its anchor (`Element::anchored`): on its side, lined up, flipped when the window cuts it
//! there, slid along the side into the window, and following the anchor when it moves or grows.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Anchor, AnchorAlign, AnchorSide, Dimension, Edges, Layer, LayoutStyle, Position, Size};
use zelazo_test::Harness;

struct Tip {
    anchor: Anchor,
    left: f32,
    top: f32,
    width: f32,
}

#[derive(Clone, Debug)]
enum Msg {
    Move(f32, f32),
    Widen(f32),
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

fn at(left: f32, top: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            left: Some(left),
            top: Some(top),
            right: None,
            bottom: None,
        },
        ..sized(width, height)
    }
}

impl App for Tip {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Move(left, top) => (self.left, self.top) = (left, top),
            Msg::Widen(width) => self.width = width,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let tip = Element::container("tip")
            .layout(sized(60.0, 30.0))
            .layer(Layer::Tooltip)
            .anchored(self.anchor)
            .child(Element::container("dot").layout(at(5.0, 5.0, 4.0, 4.0)));
        Element::container("root").child(
            Element::container("button")
                .layout(at(self.left, self.top, self.width, 20.0))
                .child(tip),
        )
    }
}

fn harness(anchor: Anchor, left: f32, top: f32) -> Harness<Tip> {
    Harness::new(Tip {
        anchor,
        left,
        top,
        width: 40.0,
    })
    .size(320, 240)
}

fn spot(ui: &mut Harness<Tip>, key: &str) -> (f32, f32) {
    ui.rect(key).map_or((f32::NAN, f32::NAN), |rect| (rect.x, rect.y))
}

#[test]
fn a_box_lies_on_the_side_of_its_anchor_lined_up_as_asked() {
    let below = Anchor::new(AnchorSide::Bottom).gap(4.0);
    assert_eq!(spot(&mut harness(below, 100.0, 50.0), "tip"), (100.0, 74.0));
    assert_eq!(
        spot(&mut harness(below.align(AnchorAlign::Center), 100.0, 50.0), "tip"),
        (90.0, 74.0)
    );
    assert_eq!(
        spot(&mut harness(below.align(AnchorAlign::End), 100.0, 50.0), "tip"),
        (80.0, 74.0)
    );
    let above = Anchor::new(AnchorSide::Top).gap(4.0);
    assert_eq!(spot(&mut harness(above, 100.0, 50.0), "tip"), (100.0, 16.0));
    let right = Anchor::new(AnchorSide::Right).gap(2.0).align(AnchorAlign::Center);
    assert_eq!(spot(&mut harness(right, 100.0, 50.0), "tip"), (142.0, 45.0));
    let left = Anchor::new(AnchorSide::Left).align(AnchorAlign::End);
    let mut left = harness(left, 100.0, 50.0);
    assert_eq!(spot(&mut left, "tip"), (40.0, 40.0));
    assert_eq!(spot(&mut left, "dot"), (45.0, 45.0), "what is in it moves with it");
    left.assert_clean();
}

#[test]
fn a_box_the_window_cuts_goes_to_the_other_side_or_slides_along() {
    let below = Anchor::new(AnchorSide::Bottom).gap(4.0).margin(8.0);
    let mut ui = harness(below, 100.0, 200.0);
    assert_eq!(
        spot(&mut ui, "tip"),
        (100.0, 166.0),
        "no room below the anchor, so above it"
    );
    ui.send(Msg::Move(290.0, 50.0));
    assert_eq!(
        spot(&mut ui, "tip"),
        (252.0, 74.0),
        "back below, slid left to the margin"
    );
    ui.send(Msg::Move(-30.0, 50.0));
    assert_eq!(spot(&mut ui, "tip"), (8.0, 74.0));
    ui.assert_clean();

    let right = Anchor::new(AnchorSide::Right);
    let mut ui = harness(right, 250.0, 100.0);
    assert_eq!(
        spot(&mut ui, "tip"),
        (190.0, 100.0),
        "no room on the right, so on the left"
    );

    let mut ui = Harness::new(Tip {
        anchor: Anchor::new(AnchorSide::Bottom).gap(4.0),
        left: 100.0,
        top: 10.0,
        width: 40.0,
    })
    .size(320, 60);
    assert_eq!(
        spot(&mut ui, "tip"),
        (100.0, 30.0),
        "room on neither side, so slid into the window over the anchor"
    );
}

#[test]
fn a_box_follows_its_anchor_when_it_grows() {
    let mut ui = harness(Anchor::new(AnchorSide::Bottom).align(AnchorAlign::End), 100.0, 50.0);
    assert_eq!(spot(&mut ui, "tip"), (80.0, 70.0));
    ui.send(Msg::Widen(100.0));
    assert_eq!(spot(&mut ui, "tip"), (140.0, 70.0));
    ui.assert_clean();
}

struct Menu {
    top: f32,
}

impl App for Menu {
    type Msg = f32;

    fn update(&mut self, top: f32) -> Task<f32> {
        self.top = top;
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<f32> {
        let items = (0..10).map(|index| Element::container(format!("item{index}")).layout(sized(80.0, 20.0)));
        let menu = Element::container("menu")
            .layout(LayoutStyle {
                direction: zelazo_ir::FlexDirection::Column,
                overflow_y: zelazo_ir::Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .layer(Layer::Popup)
            .anchored(Anchor::new(AnchorSide::Bottom).margin(8.0).fit())
            .with_children(items);
        Element::container("root").child(
            Element::container("button")
                .layout(at(100.0, self.top, 80.0, 20.0))
                .child(menu),
        )
    }
}

#[test]
fn a_fitted_box_is_cut_to_the_room_the_window_leaves_and_scrolls() {
    let mut ui = Harness::new(Menu { top: 50.0 }).size(320, 240);
    let menu = |ui: &mut Harness<Menu>| {
        let layout = ui.layout().unwrap();
        let node = layout.get(&zelazo_ir::NodeKey::from("menu")).unwrap();
        (node.rect.y, node.rect.height, node.max_scroll.height)
    };
    assert_eq!(
        menu(&mut ui),
        (70.0, 162.0, 38.0),
        "below the button down to the margin"
    );
    ui.scroll("menu", 0.0, 100.0).unwrap();
    assert_eq!(ui.rect("item9").unwrap().y, 70.0 + 180.0 - 38.0, "scrolled to its end");
    ui.send(180.0);
    assert_eq!(menu(&mut ui), (8.0, 172.0, 28.0), "above when there is more room there");
    ui.send(100.0);
    assert_eq!(menu(&mut ui), (120.0, 112.0, 88.0));
    ui.resize(320, 400);
    assert_eq!(menu(&mut ui), (120.0, 200.0, 0.0), "whole when the window grows");
    ui.assert_clean();
}

struct Scrolled;

impl App for Scrolled {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let tip = Element::container("tip")
            .layout(sized(60.0, 30.0))
            .layer(Layer::Tooltip)
            .anchored(Anchor::new(AnchorSide::Top));
        let page = Element::container("page")
            .layout(LayoutStyle {
                overflow_y: zelazo_ir::Overflow::ScrollHidden,
                ..at(0.0, 0.0, 320.0, 100.0)
            })
            .child(
                Element::container("sheet").layout(at(0.0, 0.0, 320.0, 600.0)).child(
                    Element::container("button")
                        .layout(at(10.0, 300.0, 40.0, 20.0))
                        .child(tip),
                ),
            );
        Element::container("root").child(page)
    }
}

#[test]
fn a_box_floating_against_an_anchor_that_scrolled_out_of_its_clip_is_hidden() {
    let mut ui = Harness::new(Scrolled).size(320, 240);
    let visible = |ui: &mut Harness<Scrolled>| {
        ui.layout()
            .ok()
            .and_then(|layout| Some(layout.get(&"tip".into())?.visible))
    };
    assert_eq!(visible(&mut ui), Some(false), "the button is below the clip");
    ui.scroll("page", 0.0, 250.0).unwrap();
    assert_eq!(visible(&mut ui), Some(true), "scrolled into view");
}
