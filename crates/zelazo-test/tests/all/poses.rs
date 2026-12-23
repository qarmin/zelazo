//! Every interactive node put through hover, press and focus without hand-written input, and what each pose shows.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, NodeKey, Position, Size, Style};
use zelazo_scene::Part;
use zelazo_test::{Harness, Pose, PoseFault, PoseSweep, Selector};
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

fn at(element: Element<Msg>, (left, top): (f32, f32), (width, height): (f32, f32)) -> Element<Msg> {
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
