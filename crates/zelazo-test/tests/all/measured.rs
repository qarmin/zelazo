//! A view that follows its own laid out size: `ViewCx::size` gives the size a node had in the last layout, and a
//! change of it builds the view again, as an M3 list item puts its icon at the top once it is 80px high.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Align, Dimension, LayoutStyle, Size};
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Grow,
}

#[derive(Default)]
struct Item {
    lines: u8,
    builds: std::cell::Cell<u32>,
}

const TALL: f32 = 80.0;

impl App for Item {
    type Msg = Msg;

    fn update(&mut self, Msg::Grow: Msg) -> Task<Msg> {
        self.lines += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        self.builds.set(self.builds.get() + 1);
        let tall = cx.size("item").is_some_and(|size| size.height >= TALL);
        let lines = (0..=self.lines).map(|line| {
            Element::container(format!("line-{line}")).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(24.0),
                },
                ..LayoutStyle::default()
            })
        });
        let text = Element::container("text")
            .layout(LayoutStyle {
                direction: zelazo_ir::FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children(lines);
        let icon = Element::container("icon").layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(24.0),
                height: Dimension::Px(24.0),
            },
            ..LayoutStyle::default()
        });
        Element::container("root")
            .layout(LayoutStyle {
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .child(
                Element::container("item")
                    .layout(LayoutStyle {
                        padding: zelazo_ir::Edges::all(8.0),
                        align_items: if tall { Align::Start } else { Align::Center },
                        ..LayoutStyle::default()
                    })
                    .with_children([icon, text]),
            )
    }
}

#[test]
fn a_view_follows_the_laid_out_size_of_a_node_it_asks_about() {
    let mut ui = Harness::new(Item::default()).size(320, 240);
    let icon_top = |ui: &mut Harness<Item>| ui.rect("icon").unwrap().y - ui.rect("item").unwrap().y;
    assert_eq!(ui.rect("item").unwrap().height, 40.0);
    assert_eq!(icon_top(&mut ui), 8.0, "one line: the icon in the middle");
    ui.send(Msg::Grow);
    assert_eq!(ui.rect("item").unwrap().height, 64.0);
    assert_eq!(
        icon_top(&mut ui),
        20.0,
        "two lines, lower than 80px: still in the middle"
    );
    ui.send(Msg::Grow);
    assert_eq!(ui.rect("item").unwrap().height, 88.0);
    assert_eq!(icon_top(&mut ui), 8.0, "three lines: at the top, in the same frame");
    let builds = ui.app().builds.get();
    ui.frame().unwrap();
    assert_eq!(ui.app().builds.get(), builds, "a size that stays builds nothing");
    assert!(ui.failures().unwrap().is_empty());
}

struct Widens;

impl App for Widens {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let wide = cx.size("page").is_some_and(|size| size.width > 400.0);
        let mut layout = LayoutStyle::default();
        layout.size.width = Dimension::Percent(100.0);
        Element::container("page")
            .layout(layout)
            .with_children(wide.then(|| Element::text("aside", "Room for more")))
    }
}

#[test]
fn a_node_built_for_a_new_size_is_found_at_once() {
    let mut ui = Harness::new(Widens).size(300, 200);
    ui.rect("aside").unwrap_err();
    ui.resize(600, 200);
    ui.rect("aside").unwrap();
    ui.resize(300, 200);
    ui.rect("aside").unwrap_err();
}
