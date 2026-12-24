//! Scrolling is no coming and going: a part with a motion is there at once when it is scrolled into sight and gone at
//! once when it is scrolled out, where one that comes or goes fades.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Node, Overflow, Role, Size, Style, tokens::motion};
use zelazo_scene::Op;
use zelazo_test::Harness;
use zelazo_widgets::{label, virtual_list};

const ROW: f32 = 20.0;
const ROWS: usize = 100;

fn with_motion(mut node: Node) -> Node {
    node.style.effects.motion = Some(motion::QUICK.into());
    node
}

/// Rows with a motion of their own in a plain page beside a virtual list in a box with one.
#[derive(Default)]
struct Lists {
    /// This row is left out.
    without: Option<usize>,
}

impl App for Lists {
    type Msg = Option<usize>;

    fn update(&mut self, without: Option<usize>) -> Task<Option<usize>> {
        self.without = without;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Option<usize>> {
        let rows = (0..ROWS).filter(|row| Some(*row) != self.without).map(|row| {
            let row = label(&format!("plain-{row}"), format!("Plain {row}"));
            row.map_node(with_motion).map_node(|mut node| {
                node.layout.size.height = Dimension::Px(ROW);
                node.layout.shrink = 0.0;
                node
            })
        });
        let page = Element::container("page")
            .role(Role::ScrollView)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                size: Size {
                    width: Dimension::Px(150.0),
                    height: Dimension::Px(200.0),
                },
                ..LayoutStyle::default()
            })
            .with_children(rows);
        let list = virtual_list(cx, "list", "List", ROWS, ROW)
            .height(200.0)
            .build(|row| label(&format!("virtual-{row}"), format!("Virtual {row}")));
        let list = Element::container("moving")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(150.0),
                    height: Dimension::Px(200.0),
                },
                ..LayoutStyle::default()
            })
            .child(list)
            .map_node(with_motion);
        Element::container("root").with_children([page, list])
    }
}

/// The rows drawn, `plain` and `virtual`, by their numbers.
fn drawn(h: &mut Harness<Lists>, of: &str) -> Vec<usize> {
    let (list, _) = h.display_list().expect("a frame");
    let numbers = list.commands.iter().filter_map(|command| {
        let number = command.key.as_str().strip_prefix(of)?.strip_prefix('-')?;
        number.parse().ok()
    });
    let mut rows: Vec<usize> = numbers.collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

fn lists(scale: f32) -> Harness<Lists> {
    let mut h = Harness::new(Lists::default())
        .size(300 * scale as u32, 200 * scale as u32)
        .scale(scale);
    assert_eq!(drawn(&mut h, "plain"), (0..10).collect::<Vec<_>>());
    assert_eq!(drawn(&mut h, "virtual"), (0..10).collect::<Vec<_>>());
    h
}

#[test]
fn rows_scrolled_past_leave_nothing_behind_and_the_new_ones_are_there_at_once() {
    for scale in [1.0, 1.5, 2.0] {
        for (list, rows) in [("page", "plain"), ("list", "virtual")] {
            for by in [60.0, 600.0, -400.0] {
                let mut h = lists(scale);
                if by < 0.0 {
                    h.scroll(list, 0.0, 1000.0).unwrap();
                    h.display_list().unwrap();
                }
                h.scroll(list, 0.0, by).unwrap();
                let first = if by < 0.0 { 30 } else { (by / ROW) as usize };
                let shown = drawn(&mut h, rows);
                assert_eq!(
                    shown,
                    (first..first + 10).collect::<Vec<_>>(),
                    "{rows} by {by} at {scale}"
                );
                assert_eq!(h.next_animation_ms(), None, "{rows} by {by} at {scale}: nothing fades");
            }
        }
    }
}

#[test]
fn a_row_taken_away_still_fades_while_the_list_beside_it_is_scrolled() {
    let mut h = lists(1.0);
    h.send(Some(3));
    h.scroll("list", 0.0, 60.0).unwrap();
    assert!(drawn(&mut h, "plain").contains(&3), "on its way out");
    assert_eq!(drawn(&mut h, "virtual"), (3..13).collect::<Vec<_>>());
    h.advance(1000);
    assert!(!drawn(&mut h, "plain").contains(&3));
}

#[test]
fn a_row_pushed_out_of_sight_by_the_layout_does_not_fade_where_it_was() {
    let mut h = Harness::new(Lists { without: Some(0) }).size(300, 200);
    assert_eq!(drawn(&mut h, "plain"), (1..11).collect::<Vec<_>>());
    h.send(None);
    assert_eq!(
        drawn(&mut h, "plain"),
        (0..10).collect::<Vec<_>>(),
        "row 10 went below the edge"
    );
}

/// A box that grows as it appears, far down a page.
struct Growing;

impl App for Growing {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let sized = |height: f32| LayoutStyle {
            direction: FlexDirection::Column,
            size: Size {
                width: Dimension::Px(100.0),
                height: Dimension::Px(height),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        };
        let style = Style {
            fill: Some("#ff0000".into()),
            ..Style::default()
        }
        .enter_scale(0.5);
        Element::container("page")
            .role(Role::ScrollView)
            .layout(LayoutStyle {
                overflow_y: Overflow::Scroll,
                ..sized(200.0)
            })
            .child(Element::container("space").layout(sized(300.0)))
            .child(
                Element::container("box")
                    .layout(sized(100.0))
                    .style(style)
                    .map_node(with_motion),
            )
    }
}

#[test]
fn a_box_scrolled_into_sight_has_appeared_before() {
    let mut h = Harness::new(Growing).size(200, 200);
    h.display_list().unwrap();
    h.scroll("page", 0.0, 200.0).unwrap();
    let (list, _) = h.display_list().unwrap();
    let drawn = list
        .commands
        .iter()
        .find(|command| command.key.as_str() == "box")
        .unwrap();
    let width = match drawn.op {
        Op::Fill { rect, .. } => rect.width,
        _ => panic!("a fill"),
    };
    assert_eq!(width, 100.0, "the size it has");
    assert_eq!(h.next_animation_ms(), None);
}
