//! A drag over other nodes (`Element::carries`) while the view under it changes: nodes go away, scroll or move, another
//! window is worked on, the window draws its own title bar.

use zelazo_app::{App, DragOver, Element, Space, Task, ViewCx, WindowFrame, WindowSpec};
use zelazo_ir::{Cursor, Dimension, FlexDirection, LayoutStyle, Overflow, Size, WindowId};
use zelazo_test::{Harness, HarnessError, Selector};
use zelazo_widgets::{button, column, drag_picture, label, virtual_list, window_frame};

const TOOLS: WindowId = WindowId(1);
const ROW: f32 = 30.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Desk {
    /// Two places in a box that scrolls.
    #[default]
    Places,
    /// The second place goes away when the first is told that the drag left it.
    PlacesThatGo,
    /// The second place wants nothing of what is dragged.
    PlaceThatRefuses,
    /// The files are the rows of a long list over the places.
    List,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Told(usize, DragOver),
    Frame,
}

#[derive(Default)]
struct Files {
    desk: Desk,
    left_first: bool,
    told: Vec<(usize, DragOver)>,
}

fn place(index: usize, refuses: bool) -> Element<Msg> {
    Element::container(format!("place-{index}"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(200.0),
                height: Dimension::Px(80.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .on_drag_over(move |drag| (!refuses).then(|| Msg::Told(index, drag.clone())))
}

impl App for Files {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Told(index, drag) = msg {
            self.left_first |= index == 0 && drag == DragOver::Left;
            self.told.push((index, drag));
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let gone = self.desk == Desk::PlacesThatGo && self.left_first;
        let shown = (0..4)
            .filter(|index| !(gone && *index == 1))
            .map(|index| place(index, index == 1 && self.desk == Desk::PlaceThatRefuses));
        let shelf = Element::container("shelf")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                overflow_y: Overflow::Scroll,
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(160.0),
                },
                ..LayoutStyle::default()
            })
            .with_children(shown);
        let files = if self.desk == Desk::List {
            virtual_list(cx, "files", "Files", 200, ROW)
                .build(|i| {
                    button(cx, format!("file-{i}"), format!("File {i}"))
                        .build()
                        .carries()
                        .drag_scrolls_at_edges()
                })
                .height(120.0)
        } else {
            button(cx, "file-0", "File 0").build().carries()
        };
        let page = column(cx, "desk", Space::Md, [files, shelf]).with_children(drag_picture(cx, "picture", |_| {
            Some(label("picture-name", "A file with quite a long name"))
        }));
        window_frame(cx, "Files", page, |_| Msg::Frame)
    }

    fn windows(&self) -> Vec<WindowSpec> {
        vec![WindowSpec::new(TOOLS, "Tools", 200, 120)]
    }

    fn window_view(&self, _: WindowId, _: &ViewCx) -> Element<Msg> {
        Element::container("tools").child(Element::text("tool", "Tool"))
    }
}

fn files(desk: Desk) -> Harness<Files> {
    let app = Files {
        desk,
        ..Files::default()
    };
    Harness::new(app).size(320, 420)
}

fn middle(h: &mut Harness<Files>, key: &str) -> (f32, f32) {
    let center = h.rect(key).unwrap_or_default().center();
    (center.x, center.y)
}

/// The button is down on the first file, and the pointer over the place.
fn carry_to(h: &mut Harness<Files>, place: &str) -> Result<(f32, f32), HarnessError> {
    let from = middle(h, "file-0");
    let to = middle(h, place);
    h.press_down(Selector::Point(from.0, from.1))?;
    h.drag_to(to.0, to.1)?;
    Ok(to)
}

fn told(h: &Harness<Files>) -> Vec<(usize, &'static str)> {
    let name = |drag: &DragOver| match drag {
        DragOver::Over(_) => "over",
        DragOver::Dropped(_) => "dropped",
        DragOver::Left => "left",
    };
    h.app().told.iter().map(|(index, drag)| (*index, name(drag))).collect()
}

#[test]
fn a_place_that_goes_as_the_drag_comes_to_it_hears_nothing_and_breaks_nothing() {
    let mut h = files(Desk::PlacesThatGo);
    carry_to(&mut h, "place-0").unwrap();
    let second = middle(&mut h, "place-1");
    h.drag_to(second.0, second.1).unwrap();
    assert_eq!(told(&h), [(0, "over"), (0, "left"), (2, "over")]);
    h.assert_clean();
}

#[test]
fn a_place_that_refuses_is_no_error_and_the_pointer_says_so() {
    let mut h = files(Desk::PlaceThatRefuses);
    carry_to(&mut h, "place-0").unwrap();
    assert_eq!(h.cursor(), Cursor::Grabbing);
    let (x, y) = middle(&mut h, "place-1");
    h.drag_to(x, y).unwrap();
    assert_eq!(h.cursor(), Cursor::NotAllowed);
    h.drag_to(x + 1.0, y).unwrap();
    assert!(h.rect("picture").unwrap().x > x);
    h.drag_to(310.0, 5.0).unwrap();
    assert_eq!(h.cursor(), Cursor::Grabbing, "over nothing that listens");
    h.drag_to(x, y).unwrap();
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(told(&h), [(0, "over"), (0, "left")]);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.rect("picture").unwrap_err();
}

#[test]
fn a_release_lands_on_what_is_under_the_pointer_after_the_places_scrolled() {
    let mut h = files(Desk::Places);
    let (x, y) = carry_to(&mut h, "place-0").unwrap();
    h.scroll_at(x, y, 0.0, 80.0).unwrap();
    assert_eq!(h.rect("place-1").unwrap().center().y, y);
    h.release(Selector::Point(x, y)).unwrap();
    let told = told(&h);
    assert_eq!(told.last(), Some(&(1, "dropped")), "{told:?}");
    assert!(told.contains(&(0, "left")), "{told:?}");
}

#[test]
fn a_row_scrolled_out_of_its_list_is_still_carried() {
    let mut h = files(Desk::List);
    let from = middle(&mut h, "file-0");
    h.press_down(Selector::Point(from.0, from.1)).unwrap();
    let list = h.rect("files").unwrap();
    h.drag_to(from.0, list.y + list.height - 2.0).unwrap();
    for _ in 0..100 {
        h.advance(20);
    }
    h.rect("file-0").unwrap_err();
    h.rect("file-15").unwrap();
    let (x, y) = middle(&mut h, "place-0");
    h.drag_to(x, y).unwrap();
    h.rect("picture").unwrap();
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(told(&h), [(0, "over"), (0, "dropped")]);
    let Some((_, DragOver::Dropped(offered))) = h.app().told.last() else {
        panic!("{:?}", h.app().told);
    };
    assert_eq!(offered.from.as_str(), "file-0");
}

#[test]
fn work_on_another_window_leaves_the_drag_alone() {
    let mut h = files(Desk::Places);
    let (x, y) = carry_to(&mut h, "place-0").unwrap();
    assert!(h.select_window(TOOLS));
    h.hover("tool").unwrap();
    assert!(h.select_window(WindowId::MAIN));
    h.release(Selector::Point(x, y)).unwrap();
    assert_eq!(told(&h), [(0, "over"), (0, "dropped")]);
}

#[test]
fn the_picture_is_beside_the_pointer_under_a_title_bar_too_and_as_wide_at_the_edge_of_the_window() {
    for own_decorations in [false, true] {
        let mut h = files(Desk::Places);
        h.set_window_frame(WindowFrame {
            own_decorations,
            maximized: false,
        });
        let (x, y) = carry_to(&mut h, "place-0").unwrap();
        let picture = h.rect("picture").unwrap();
        let (dx, dy) = (picture.x - x, picture.y - y);
        assert!((10.0..20.0).contains(&dx) && (10.0..20.0).contains(&dy), "{dx} {dy}");
        h.drag_to(310.0, y).unwrap();
        let at_edge = h.rect("picture").unwrap();
        assert_eq!((at_edge.width, at_edge.height), (picture.width, picture.height));
        h.assert_clean();
    }
}
