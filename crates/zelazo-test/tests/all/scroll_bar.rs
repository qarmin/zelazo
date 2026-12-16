use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Role, Size};
use zelazo_layout::ScrollBarLook;
use zelazo_scene::{Op, Part};
use zelazo_test::Harness;
use zelazo_widgets::ElementExt;

struct Long {
    overflow: Overflow,
}

impl App for Long {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        let rows = (0..100).map(|index| {
            Element::new(format!("row-{index}"), Role::ListItem)
                .named(format!("Row {index}"))
                .on_press(())
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(20.0),
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
        });
        Element::new("list", Role::List)
            .named("List")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(200.0),
                },
                overflow_y: self.overflow,
                ..LayoutStyle::default()
            })
            .with_children(rows)
    }
}

#[test]
fn a_scrolling_node_shows_a_thumb_that_drags_and_a_track_that_jumps() {
    let mut h = Harness::new(Long {
        overflow: Overflow::Scroll,
    })
    .size(300, 300);
    let bar = |h: &mut Harness<Long>| {
        h.layout()
            .unwrap()
            .get(&"list".into())
            .unwrap()
            .scroll_bars(ScrollBarLook::default())
            .into_iter()
            .next()
            .unwrap()
    };
    let shown = bar(&mut h);
    assert!(
        (shown.thumb.height - 24.0).abs() < 0.5,
        "a tenth of the track, but never shorter: {shown:?}"
    );
    let (list, _) = h.display_list().unwrap();
    assert!(
        list.commands
            .iter()
            .any(|command| command.part == Part::VerticalScrollBar)
    );

    let (x, y) = (shown.thumb.x + 3.0, shown.thumb.y + 5.0);
    h.press_at((x, y), zelazo_app::Modifiers::NONE, 1).unwrap();
    h.drag_to(x, y + 86.0).unwrap();
    h.release_at((x, y + 86.0), 1).unwrap();
    let scrolled = h.runtime().ui().scroll[&"list".into()].y;
    assert!(
        (scrolled - 900.0).abs() < 2.0,
        "half the travel is half the content: {scrolled}"
    );
    assert!(h.runtime().log().is_empty(), "the row under the bar saw no press");

    let end = bar(&mut h).track;
    h.click((end.x + 3.0, end.y + end.height - 2.0)).unwrap();
    assert!((h.runtime().ui().scroll[&"list".into()].y - 1800.0).abs() < 1.0);
}

#[test]
fn a_node_that_hides_its_scroll_bar_still_scrolls() {
    let mut h = Harness::new(Long {
        overflow: Overflow::ScrollHidden,
    })
    .size(300, 300);
    let placed = h.layout().unwrap().get(&"list".into()).unwrap().clone();
    assert!(placed.scroll_bars(ScrollBarLook::default()).is_empty() && !placed.shows_scroll_bar());
    assert!((placed.max_scroll.height - 1800.0).abs() < 1.0);
    let (list, _) = h.display_list().unwrap();
    assert!(
        !list
            .commands
            .iter()
            .any(|command| command.part == Part::VerticalScrollBar)
    );

    h.scroll("list", 0.0, 50.0).unwrap();
    assert!((h.runtime().ui().scroll[&"list".into()].y - 50.0).abs() < 1.0);
    h.assert_clean();
}

struct Field;

impl App for Field {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let field = zelazo_widgets::text_input(cx, "name", "Name", "a long file name ".repeat(8))
            .build()
            .on_input(|_| ())
            .map_node(|mut node| {
                node.layout.size.width = Dimension::Px(120.0);
                node
            });
        Element::container("root").child(field)
    }
}

#[test]
fn a_text_field_scrolls_a_long_value_without_a_bar() {
    let mut h = Harness::new(Field).size(300, 100);
    let placed = h.layout().unwrap().get(&"name".into()).unwrap().clone();
    assert!(placed.max_scroll.width > 100.0, "{placed:?}");
    assert!(placed.scroll_bars(ScrollBarLook::default()).is_empty() && !placed.shows_scroll_bar());
    let (list, _) = h.display_list().unwrap();
    assert!(
        !list
            .commands
            .iter()
            .any(|command| command.part == Part::HorizontalScrollBar)
    );
}

#[test]
fn a_theme_sets_the_thickness_margin_and_color_of_its_scroll_bars() {
    let theme = zelazo_theme::load(
        "format = 1\nname = \"bars\"\nextends = \"dark\"\n[color]\nscroll_bar = \"#b8b8b8bf\"\n\
         [space]\nscroll_bar = 8\nscroll_bar_margin = 0\n",
    )
    .unwrap()
    .theme;
    let mut h = Harness::new(Long {
        overflow: Overflow::Scroll,
    })
    .theme(theme)
    .size(300, 300);
    let (list, _) = h.display_list().unwrap();
    let Some(Op::Fill { rect, radii, color }) = list
        .commands
        .iter()
        .find(|command| command.part == Part::VerticalScrollBar)
        .map(|command| &command.op)
    else {
        panic!("the list shows its bar");
    };
    assert_eq!(
        (rect.x, rect.y, rect.width),
        (192.0, 0.0, 8.0),
        "flush with the right edge: {rect:?}"
    );
    assert_eq!(*radii, zelazo_scene::Radii::all(4.0));
    assert_eq!((color.r, color.g, color.b, color.a), (0xb8, 0xb8, 0xb8, 0xbf));

    let (x, y) = (rect.x + 4.0, rect.y + 5.0);
    h.press_at((x, y), zelazo_app::Modifiers::NONE, 1).unwrap();
    h.drag_to(x, y + 100.0).unwrap();
    h.release_at((x, y + 100.0), 1).unwrap();
    assert!(
        h.runtime().ui().scroll[&"list".into()].y > 500.0,
        "the wider bar is grabbed where it is drawn"
    );
    assert!(h.runtime().log().is_empty());
}

#[test]
fn a_bar_widens_while_the_pointer_is_over_its_node() {
    let theme = zelazo_theme::load(
        "format = 1\nname = \"bars\"\nextends = \"dark\"\n[space]\nscroll_bar = 2\nscroll_bar_hover = 6\n",
    )
    .unwrap()
    .theme;
    let mut h = Harness::new(Long {
        overflow: Overflow::Scroll,
    })
    .theme(theme)
    .size(300, 300);
    let bar_width = |h: &mut Harness<Long>| {
        let (list, _) = h.display_list().unwrap();
        match list
            .commands
            .iter()
            .find(|command| command.part == Part::VerticalScrollBar)
            .map(|command| &command.op)
        {
            Some(Op::Fill { rect, .. }) => rect.width,
            _ => panic!("the list shows its bar"),
        }
    };
    assert_eq!(bar_width(&mut h), 2.0);
    h.hover("list").unwrap();
    assert_eq!(bar_width(&mut h), 6.0);
    h.pointer_leave();
    assert_eq!(bar_width(&mut h), 2.0);
}
