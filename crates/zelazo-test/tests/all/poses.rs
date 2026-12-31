//! Every interactive node put through hover, press and focus without hand-written input, and what each pose shows.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FocusRing, LayoutStyle, NodeKey, Overflow, Position, Size, Style};
use zelazo_scene::Part;
use zelazo_test::{Harness, Pose, PoseFault, PoseSweep, Selector, Side};
use zelazo_widgets::{ElementExt, MenuInput, MenuItem, button, nested_menu, text_input};

#[derive(Default)]
struct Form {
    name: String,
    saves: usize,
    /// The badge shows a mark outside itself while hovered: a look that leaves its node.
    loud_badge: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Save,
    Badge,
}

fn at<Msg: 'static>(element: Element<Msg>, (left, top): (f32, f32), (width, height): (f32, f32)) -> Element<Msg> {
    element.layout(LayoutStyle {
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
    })
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Save => self.saves += 1,
            Msg::Badge => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut badge = at(Element::container("badge"), (200.0, 120.0), (40.0, 40.0))
            .named("Badge")
            .style(Style {
                fill: Some("color.accent".into()),
                ..Style::default()
            })
            .on_press(Msg::Badge);
        if self.loud_badge && cx.is_hovered("badge") {
            badge = badge.child(at(
                Element::container("badge-mark").style(Style {
                    fill: Some("color.danger".into()),
                    ..Style::default()
                }),
                (-30.0, 0.0),
                (10.0, 10.0),
            ));
        }
        Element::container("root").with_children([
            at(
                text_input(cx, "name", "Name", self.name.clone())
                    .build()
                    .on_input(Msg::Name),
                (10.0, 10.0),
                (200.0, 36.0),
            ),
            // A line over the field's bottom edge, as a design draws under a field: the field is still reachable.
            at(
                Element::container("name-line").style(Style {
                    fill: Some("color.accent".into()),
                    ..Style::default()
                }),
                (10.0, 45.0),
                (200.0, 1.0),
            ),
            at(
                button(cx, "save", "Save").on_press(Msg::Save),
                (10.0, 60.0),
                (100.0, 36.0),
            ),
            at(
                button(cx, "locked", "Locked").disabled(true).on_press(Msg::Save),
                (120.0, 60.0),
                (100.0, 36.0),
            ),
            badge,
        ])
    }
}

fn form(loud_badge: bool) -> Harness<Form> {
    Harness::new(Form {
        name: "Ola".to_owned(),
        loud_badge,
        ..Form::default()
    })
    .size(320, 200)
}

fn ring_count(h: &mut Harness<Form>) -> usize {
    h.display_list()
        .expect("a frame")
        .0
        .commands
        .iter()
        .filter(|command| command.part == Part::Focus)
        .count()
}

#[test]
fn a_press_on_a_text_field_with_text_focuses_it_without_a_ring_held_or_released() {
    let mut h = form(false);
    h.press_down(Selector::at("name", 20.0, 18.0)).unwrap();
    assert_eq!(h.runtime().ui().focus, Some(NodeKey::new("name")));
    assert_eq!(ring_count(&mut h), 0, "the ring showed while the field was held");
    h.release(Selector::at("name", 20.0, 18.0)).unwrap();
    assert_eq!(ring_count(&mut h), 0);
    h.key(zelazo_test::Key::Tab).unwrap();
    h.key(zelazo_test::Key::Tab).unwrap();
    assert_eq!(ring_count(&mut h), 1, "focus from the keyboard shows it");
}

#[test]
fn every_node_takes_the_poses_it_can_and_a_clean_form_has_no_faults() {
    let mut h = form(false);
    assert_eq!(h.poses_of(&NodeKey::new("name")), Pose::ALL);
    assert_eq!(h.poses_of(&NodeKey::new("locked")), [Pose::Hovered, Pose::Pressed]);
    assert!(h.poses_of(&NodeKey::new("root")).is_empty());
    let report = h.sweep_poses(&PoseSweep::default()).unwrap();
    assert!(report.problems().is_empty(), "{:#?}", report.problems());
    let visited: Vec<(&str, Pose)> = report.looks.iter().map(|look| (look.key.as_str(), look.pose)).collect();
    assert_eq!(
        visited,
        [
            ("name", Pose::Hovered),
            ("name", Pose::Pressed),
            ("name", Pose::Focused),
            ("save", Pose::Hovered),
            ("save", Pose::Pressed),
            ("save", Pose::Focused),
            ("locked", Pose::Hovered),
            ("locked", Pose::Pressed),
            ("badge", Pose::Hovered),
            ("badge", Pose::Pressed),
            ("badge", Pose::Focused),
        ]
    );
    let save_hovered = &report.looks[3];
    assert!(
        save_hovered
            .lines
            .iter()
            .any(|line| line.contains("(save)") && line.contains("fill")),
        "{:?}",
        save_hovered.lines
    );
    let rings: Vec<(&str, Pose)> = report
        .looks
        .iter()
        .filter(|look| look.ring)
        .map(|look| (look.key.as_str(), look.pose))
        .collect();
    assert_eq!(
        rings,
        [
            ("name", Pose::Focused),
            ("save", Pose::Focused),
            ("badge", Pose::Focused)
        ]
    );
    assert_eq!(h.app().saves, 0, "a press is taken back, never clicked");
    assert_eq!(h.runtime().ui().focus, None, "the focus is given back");
    h.assert_clean();
}

#[test]
fn a_look_that_leaves_its_node_is_reported_with_the_part_that_does() {
    let mut h = form(true);
    let look = h.look_at("badge", Pose::Hovered).unwrap();
    let [PoseFault::PaintsOutside { by, part, .. }] = look.faults.as_slice() else {
        panic!("{:?}", look.faults);
    };
    assert_eq!((by.as_str(), *part), ("badge-mark", Part::Fill));
    assert_eq!(h.runtime().ui().hover, None, "the pointer left again");
}

#[test]
fn a_sweep_with_pictures_writes_a_sheet_of_every_node_at_rest_and_in_each_pose() {
    let mut h = form(false);
    let report = h
        .sweep_poses(&PoseSweep {
            within: None,
            poses: vec![Pose::Pressed, Pose::Focused],
            pictures: true,
        })
        .unwrap();
    let keys: Vec<&str> = report.rows.iter().map(|row| row.key.as_str()).collect();
    assert_eq!(keys, ["name", "save", "locked", "badge"]);
    assert_eq!(
        report.rows[2].posed.len(),
        1,
        "a disabled button is pressed, never focused"
    );
    let sheet = report.sheet().unwrap().expect("pictures");
    assert_eq!(sheet.width(), 4 + 3 * (360 + 4));
    let dir = std::env::temp_dir().join(format!("zelazo-poses-{}", std::process::id()));
    report.write(&dir, "form").unwrap();
    assert!(dir.join("form.png").exists() && dir.join("form.json").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The submenu open in it.
#[derive(Default)]
struct Menus(Vec<usize>);

impl App for Menus {
    type Msg = MenuInput;

    fn update(&mut self, input: MenuInput) -> Task<MenuInput> {
        if let MenuInput::Open(path) = input {
            self.0 = path;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<MenuInput> {
        let items = [MenuItem::new("New").submenu(["Folder", "File"]), MenuItem::new("Close")];
        Element::container("root").child(nested_menu(cx, "menu", (10.0, 10.0), &items, &self.0, |input| input))
    }
}

#[test]
fn a_submenu_open_beside_its_entry_is_no_paint_of_the_entry_outside_itself() {
    let mut h = Harness::new(Menus::default()).size(500, 200);
    let look = h.look_at("menu-item-0", Pose::Hovered).unwrap();
    assert_eq!(h.app().0, [0], "the pointer opened it");
    assert_eq!(look.faults, []);
    let report = h.sweep_poses(&PoseSweep::default()).unwrap();
    assert_eq!(report.problems(), Vec::<String>::new());
}

/// Three controls: one with its ring off, one that says so by its own look, one partly cut off by its box.
struct Focuses {
    padded: bool,
}

impl App for Focuses {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let control = |key: &'static str, style: Style| {
            Element::container(key)
                .named(key)
                .style(style.focus_ring(FocusRing::Hidden))
                .on_press(())
        };
        let lit = Style {
            fill: (cx.focused().is_some_and(|focus| focus.key == "lit")).then(|| "color.accent".into()),
            ..Style::default()
        };
        let edge = if self.padded { 10.0 } else { -10.0 };
        let corner = at(
            Element::container("corner").named("Corner").on_press(()),
            (edge, edge),
            (40.0, 20.0),
        );
        let clipping = Element::container("clipping").layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        });
        let clipping = at(
            Element::container("box").child(clipping.child(corner)),
            (100.0, 100.0),
            (100.0, 60.0),
        );
        Element::container("root").with_children([
            at(control("dark", Style::default()), (10.0, 10.0), (40.0, 20.0)),
            at(control("lit", lit), (60.0, 10.0), (40.0, 20.0)),
            clipping,
        ])
    }
}

#[test]
fn a_focus_nobody_sees_and_a_ring_cut_off_are_told_of() {
    let faults = |padded: bool, window: (u32, u32)| {
        let mut h = Harness::new(Focuses { padded }).size(window.0, window.1);
        let report = h.sweep_poses(&PoseSweep {
            poses: vec![Pose::Focused],
            ..PoseSweep::default()
        });
        let looks = report.expect("a sweep").looks;
        let faulty = looks.into_iter().filter(|look| !look.faults.is_empty());
        faulty
            .map(|look| (look.key.to_string(), look.faults))
            .collect::<Vec<_>>()
    };
    let dark = ("dark".to_owned(), vec![PoseFault::UnseenFocus]);
    let corner = PoseFault::CutRing {
        sides: vec![Side::Left, Side::Top],
    };
    assert_eq!(
        faults(false, (300, 200)),
        [dark.clone(), ("corner".to_owned(), vec![corner])]
    );
    assert_eq!(faults(true, (300, 200)), [dark]);
}

#[test]
fn a_node_that_has_the_focus_already_is_compared_with_itself_without_it() {
    let mut h = Harness::new(Focuses { padded: true }).size(300, 200);
    h.focus("lit").unwrap();
    let look = h.look_at("lit", Pose::Focused).unwrap();
    assert_eq!(look.faults, []);
    assert!(!look.lines.is_empty());
    assert_eq!(h.runtime().ui().focus, Some(NodeKey::new("lit")));
}

#[test]
fn a_fault_of_a_pose_is_told_in_words_with_what_mends_it() {
    let mut h = Harness::new(Focuses { padded: false }).size(300, 200);
    let problems = h.sweep_poses(&PoseSweep::default()).unwrap().problems();
    let corner = problems
        .iter()
        .find(|line| line.starts_with("corner focused: "))
        .unwrap();
    assert!(corner.contains("cut off at the left, top; let"), "{corner}");
}

/// A box that scrolls to the focus of the control cut at its bottom, and a control that is there only while the box is
/// at its top, as the rows of a list are only while they are in sight.
struct Scrolling;

impl App for Scrolling {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let control = |key: &'static str| Element::container(key).named(key).on_press(());
        let scrolled = at(Element::container("box"), (20.0, 20.0), (200.0, 100.0)).map_node(|mut node| {
            node.layout.overflow_y = Overflow::Scroll;
            node
        });
        let at_top = (cx.scroll("box").y == 0.0).then(|| at(control("early"), (20.0, 150.0), (60.0, 24.0)));
        let cut = at(control("cut"), (10.0, 90.0), (60.0, 24.0));
        Element::container("root").with_children([scrolled.child(cut)].into_iter().chain(at_top))
    }
}

#[test]
fn a_sweep_visits_what_the_scroll_of_an_earlier_pose_took_away_for_a_while() {
    let mut h = Harness::new(Scrolling).size(300, 200);
    let report = h.sweep_poses(&PoseSweep {
        poses: vec![Pose::Focused],
        ..PoseSweep::default()
    });
    let seen: Vec<String> = (report.expect("a sweep").looks.iter())
        .map(|look| look.key.to_string())
        .collect();
    assert_eq!(seen, ["cut", "early"]);
}

/// A list whose first row runs out of its box, a fault that has nothing to do with the focus.
struct Spilling;

impl App for Spilling {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let spilled = at(Element::container("spilled"), (0.0, 0.0), (60.0, 90.0));
        let small = at(Element::container("small"), (10.0, 10.0), (60.0, 60.0)).child(spilled);
        let far = at(
            button(cx, "far", "Far").on_press(Msg::Save),
            (10.0, 600.0),
            (90.0, 36.0),
        );
        at(Element::container("page"), (0.0, 0.0), (300.0, 200.0))
            .map_node(|mut node| {
                node.layout.overflow_y = Overflow::Scroll;
                node
            })
            .with_children([small, far])
    }
}

#[test]
fn a_fault_that_scrolled_along_with_the_focus_is_not_told_again() {
    let mut ui = Harness::new(Spilling).size(300, 200);
    ui.frame().unwrap();
    assert_eq!(ui.failures().unwrap().len(), 1);
    let look = ui.look_at("far", Pose::Focused).unwrap();
    assert_eq!(look.faults, []);
}
