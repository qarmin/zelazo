//! `VirtualList::build_keyed`: a row whose place in the list changed glides there, and nothing else makes rows glide: a
//! scroll, a list pushed down by what comes above it, a wider window.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Size, Style};
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_widgets::virtual_list;

const ROW: f32 = 20.0;
const BANNER: f32 = 50.0;

struct Queue {
    items: Vec<u32>,
    banner: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Items(Vec<u32>),
    Banner(bool),
}

impl App for Queue {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Items(items) => self.items = items,
            Msg::Banner(shown) => self.banner = shown,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let banner = self.banner.then(|| {
            Element::container("banner").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(BANNER),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
        });
        let item = |row: usize| self.items.get(row).copied().unwrap_or_default();
        let list = virtual_list(cx, "queue", "Queue", self.items.len(), ROW)
            .height(102.0)
            .build_keyed(item, |row| {
                Element::container(format!("item-{}", item(row)))
                    .layout(LayoutStyle {
                        grow: 1.0,
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        fill: Some("#ff0000".into()),
                        ..Style::default()
                    })
            });
        Element::container("root")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children(banner)
            .child(list)
    }
}

fn open(count: u32) -> Harness<Queue> {
    let queue = Queue {
        items: (0..count).collect(),
        banner: false,
    };
    let mut ui = Harness::new(queue).size(200, 300);
    ui.frame().expect("the first frame");
    ui
}

/// Where the item is drawn now, above and below the window too.
fn y(ui: &mut Harness<Queue>, item: u32) -> f32 {
    let key = format!("item-{item}");
    let (list, _) = ui.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == key => Some(rect.y),
            _ => None,
        })
        .expect("the item is drawn")
}

fn at(row: u32) -> f32 {
    1.0 + row as f32 * ROW
}

#[test]
fn rows_glide_to_their_new_places_when_others_come_go_or_change_places() {
    let mut ui = open(10);
    for (items, item, from, to) in [
        (vec![0, 2, 3, 4, 5, 6, 7, 8, 9], 3, 3, 2),
        (vec![90, 0, 2, 3, 4, 5, 6, 7, 8, 9], 3, 2, 3),
        (vec![4, 0, 2, 3, 90, 5, 6, 7, 8, 9], 4, 4, 0),
    ] {
        ui.send(Msg::Items(items));
        assert_eq!(y(&mut ui, item), at(from), "it starts where it was");
        ui.clock().advance(40);
        let between = y(&mut ui, item);
        let (low, high) = (at(from.min(to)), at(from.max(to)));
        assert!(between > low && between < high, "on its way: {between}");
        ui.clock().advance(200);
        assert_eq!(y(&mut ui, item), at(to));
        assert_eq!(ui.next_animation_ms(), None);
    }
    ui.assert_clean();
}

#[test]
fn a_row_that_comes_is_at_its_place_at_once() {
    let mut ui = open(3);
    ui.send(Msg::Items(vec![0, 50, 1, 2]));
    assert_eq!(y(&mut ui, 50), at(1));
    assert_eq!(y(&mut ui, 1), at(1), "and the one it pushes down starts there");
}

#[test]
fn a_scroll_a_banner_above_and_a_wider_window_carry_the_rows_at_once() {
    let mut ui = open(100);
    ui.scroll("queue", 0.0, 30.0).unwrap();
    assert_eq!(y(&mut ui, 2), at(2) - 30.0);
    assert_eq!(ui.next_animation_ms(), None);
    ui.send(Msg::Banner(true));
    assert_eq!(y(&mut ui, 2), at(2) - 30.0 + BANNER);
    assert_eq!(ui.next_animation_ms(), None);
    ui.resize(260, 300);
    assert_eq!(y(&mut ui, 2), at(2) - 30.0 + BANNER);
    assert_eq!(ui.next_animation_ms(), None);
    ui.scroll("queue", 0.0, 7.0).unwrap();
    let items = (0..100).filter(|item| *item != 1).collect();
    ui.send(Msg::Items(items));
    assert_eq!(y(&mut ui, 4), at(4) - 37.0 + BANNER, "from where the scroll took it");
    ui.clock().advance(200);
    assert_eq!(y(&mut ui, 4), at(3) - 37.0 + BANNER);
}

#[test]
fn a_scroll_far_down_a_long_list_moves_no_row_by_itself() {
    let mut ui = open(2_000_000);
    ui.scroll("queue", 0.0, 30_000_000.0).unwrap();
    for _ in 0..5 {
        let item = 1_500_002;
        let before = y(&mut ui, item);
        ui.scroll("queue", 0.0, 3.0).unwrap();
        assert_eq!(y(&mut ui, item), before - 3.0);
        assert_eq!(ui.next_animation_ms(), None);
    }
}
