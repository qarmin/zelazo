//! The explorer: what it leaves alone, what it reports, and that a seed repeats a run.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Position, Role, Size};
use zelazo_test::{Action, DesignFor, Explore, Harness, Problem, Rule};
use zelazo_widgets::{ElementExt, button, column, dialog, error_text, label, muted, row, text_input};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Add,
    Wipe,
    Trap,
    Forget,
}

#[derive(Default)]
struct Page {
    count: u32,
    wiped: bool,
    trapped: bool,
    forgotten: u32,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Add => self.count += 1,
            Msg::Wipe => self.wiped = true,
            Msg::Trap => self.trapped = true,
            Msg::Forget => self.forgotten += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut root = column(
            cx,
            "root",
            Space::Md,
            [
                button(cx, "add", "Add").on_press(Msg::Add),
                row(
                    cx,
                    "service",
                    Space::Md,
                    [button(cx, "wipe", "Wipe").on_press(Msg::Wipe)],
                )
                .destructive(),
                button(cx, "trap", "Trap").on_press(Msg::Trap),
                muted("count", format!("{}", self.count)),
            ],
        );
        if self.trapped {
            root = root.child(dialog(cx, "stuck", "Stuck", [muted("no-way-out", "Nothing to press")]));
        }
        root
    }
}

fn clicked(steps: &[zelazo_test::Step], key: &str) -> bool {
    steps
        .iter()
        .any(|step| matches!(&step.action, Action::Click { key: clicked } if clicked.as_str() == key))
}

#[test]
fn a_destructive_subtree_and_a_denied_node_are_never_acted_on() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    let report = h
        .explore(&Explore::new(1).steps(200).blind_percent(0).deny("trap"))
        .unwrap();
    assert!(report.passed(), "{}", report.summary());
    assert!(!h.app().wiped);
    assert!(!clicked(&report.steps, "wipe"));
    assert!(!clicked(&report.steps, "trap"));
    assert!(h.app().count > 0);
    assert!(!report.hits.contains_key(&"wipe".into()));
}

#[test]
fn a_modal_with_no_way_out_is_an_error_with_the_steps_and_the_frame() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    let report = h.explore(&Explore::new(2).steps(300).blind_percent(0)).unwrap();
    let error = report.errors().next().expect("the trap is found");
    assert_eq!(error.rule, Rule::ModalWithoutExit);
    assert_eq!(
        error.node.as_ref().map(zelazo_ir::NodeKey::as_str),
        Some("stuck-backdrop")
    );
    assert!(report.evidence.png_after.is_some() && report.evidence.tree_before.is_some());
    assert_eq!(
        report.steps.len(),
        error.step.unwrap() + 1,
        "the run stops at the first error"
    );
    assert!(report.summary().contains("Last steps before the first error"));
}

#[test]
fn the_application_check_runs_after_every_step() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    let plan = Explore::new(3).steps(100).blind_percent(0).deny("trap");
    let report = h
        .explore_checked(&plan, |page| {
            if page.count >= 3 {
                vec![format!("the count went to {}", page.count)]
            } else {
                Vec::new()
            }
        })
        .unwrap();
    let error = report.errors().next().expect("the check fails once the count is 3");
    assert_eq!((error.rule, error.detail.as_str()), (Rule::App, "the count went to 3"));
}

#[test]
fn the_same_seed_takes_the_same_steps() {
    let run = |seed| {
        let mut h = Harness::new(Page::default()).size(400, 300);
        h.explore(&Explore::new(seed).steps(80).deny("trap")).unwrap().steps
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8));
}

#[derive(Default)]
struct Dead {
    beside_a_field: bool,
}

impl App for Dead {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        // A press is heard on the way down, the application ignores it and the node shows no state of its own.
        let nothing = Element::new("nothing", Role::Button)
            .named("Nothing")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(80.0),
                    height: Dimension::Px(30.0),
                },
                ..LayoutStyle::default()
            })
            .on_pointer_down(|_| Msg::Forget);
        if self.beside_a_field {
            // A press on the button takes the focus and with it the caret from the field.
            let field = text_input(cx, "field", "Field", "").build().on_input(|_| Msg::Forget);
            column(cx, "root", Space::Md, [nothing, field])
        } else {
            column(cx, "root", Space::Md, [nothing])
        }
    }
}

#[test]
fn a_control_that_never_does_anything_is_a_warning_not_an_error() {
    let mut h = Harness::new(Dead::default()).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(60).blind_percent(0)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    let warning = report.warnings().next().expect("the dead button is reported");
    assert_eq!(
        (warning.rule, warning.node.as_ref().map(zelazo_ir::NodeKey::as_str)),
        (Rule::DeadControl, Some("nothing"))
    );
}

#[test]
fn a_dead_control_is_found_beside_a_field_that_loses_its_caret_to_it() {
    let mut h = Harness::new(Dead { beside_a_field: true }).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(80).blind_percent(0)).unwrap();
    let dead = |problem: &&Problem| problem.rule == Rule::DeadControl;
    let dead: Vec<_> = report
        .warnings()
        .filter(dead)
        .filter_map(|problem| problem.node.as_ref())
        .map(zelazo_ir::NodeKey::as_str)
        .collect();
    assert_eq!(dead, ["nothing"]);
}

struct Glazed;

impl App for Glazed {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let glass = Element::container("glass")
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: Some(0.0),
                    top: Some(0.0),
                    right: Some(0.0),
                    bottom: Some(0.0),
                },
                ..LayoutStyle::default()
            })
            .on_pointer_down(|_| Msg::Add);
        let under = Element::container("under")
            .child(button(cx, "save", "Save").on_press(Msg::Forget))
            .child(glass);
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "add", "Add").on_press(Msg::Add), under],
        )
    }
}

#[test]
fn a_control_something_always_lies_over_is_a_warning_that_names_what_does() {
    let mut h = Harness::new(Glazed).size(300, 200);
    let report = h.explore(&Explore::new(4).steps(60).blind_percent(0)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    let unreachable: Vec<_> = report
        .warnings()
        .filter(|warning| warning.rule == Rule::UnreachableControl)
        .collect();
    let [warning] = unreachable.as_slice() else {
        panic!("one control is unreachable: {}", report.summary());
    };
    assert_eq!(warning.node.as_ref().map(zelazo_ir::NodeKey::as_str), Some("save"));
    assert!(warning.detail.contains("glass lies over it"), "{}", warning.detail);
}

#[test]
fn the_report_is_written_as_markdown_and_steps() {
    let mut h = Harness::new(Page::default()).size(400, 300);
    let report = h.explore(&Explore::new(5).steps(20).deny("trap")).unwrap();
    let dir = std::env::temp_dir().join(format!("zelazo-explore-{}", std::process::id()));
    report.write(&dir).unwrap();
    let steps = std::fs::read_to_string(dir.join("steps.jsonl")).unwrap();
    assert_eq!(steps.lines().count(), report.steps.len());
    assert!(
        std::fs::read_to_string(dir.join("report.md"))
            .unwrap()
            .starts_with("# Exploration, seed 5")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Debug, PartialEq)]
enum Device {
    Open,
    DeleteAll,
    Count,
}

#[derive(Default)]
struct Service {
    open: bool,
    deleted: bool,
    counted: u32,
}

impl App for Service {
    type Msg = Device;

    fn update(&mut self, msg: Device) -> Task<Device> {
        match msg {
            Device::Open => self.open = true,
            Device::DeleteAll => self.deleted = true,
            Device::Count => self.counted += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Device> {
        let mut children = vec![
            button(cx, "open", "Service menu").on_press(Device::Open),
            button(cx, "count", "Count").on_press(Device::Count),
        ];
        if self.open {
            children.push(button(cx, "wipe-all", "Delete all records").on_press(Device::DeleteAll));
        }
        column(cx, "root", Space::Md, children)
    }
}

#[test]
fn on_live_data_a_control_that_looks_destructive_is_never_pressed_unless_allowed() {
    let mut h = Harness::new(Service::default()).size(400, 300);
    let report = h.explore(&Explore::new(1).steps(120).live()).unwrap();
    assert!(report.passed(), "{}", report.summary());
    assert!(h.app().open && !h.app().deleted);
    let warning = report
        .warnings()
        .find(|problem| problem.rule == Rule::UnmarkedDestructive)
        .unwrap();
    assert_eq!(warning.node.as_ref().map(zelazo_ir::NodeKey::as_str), Some("wipe-all"));

    let mut h = Harness::new(Service::default()).size(400, 300);
    h.explore(&Explore::new(1).steps(120).live().allow_unmarked()).unwrap();
    assert!(h.app().deleted);
}

#[test]
fn on_live_data_a_first_screen_with_an_unmarked_destructive_control_refuses_to_start() {
    let mut h = Harness::new(Service {
        open: true,
        ..Service::default()
    })
    .size(400, 300);
    let report = h.explore(&Explore::new(1).steps(50).live()).unwrap();
    let error = report.errors().next().unwrap();
    assert_eq!(error.rule, Rule::Refused);
    assert!(error.detail.contains("wipe-all"), "{}", error.detail);
    assert!(report.steps.is_empty());
}

#[test]
fn on_mock_data_an_unmarked_destructive_control_is_a_warning_and_is_pressed() {
    let mut h = Harness::new(Service {
        open: true,
        ..Service::default()
    })
    .size(400, 300);
    let report = h.explore(&Explore::new(1).steps(120)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    assert!(
        report
            .warnings()
            .any(|problem| problem.rule == Rule::UnmarkedDestructive)
    );
    assert!(h.app().deleted);
}

#[test]
fn only_keeps_the_explorer_inside_the_named_nodes_and_step_ms_paces_it() {
    let mut h = Harness::new(Service::default()).size(400, 300);
    let started = std::time::Instant::now();
    let report = h.explore(&Explore::new(1).steps(20).only("count").step_ms(5)).unwrap();
    assert!(started.elapsed() >= std::time::Duration::from_millis(100));
    assert!(!h.app().open && h.app().counted > 0);
    assert!(
        report
            .steps
            .iter()
            .all(|step| step.action.node().is_none_or(|key| key.as_str() == "count"))
    );
}

struct Warned;

impl App for Warned {
    type Msg = Device;

    fn update(&mut self, _: Device) -> Task<Device> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Device> {
        let red = Element::container("red")
            .child(error_text("red-label", "Proceed"))
            .on_press(Device::Count);
        column(cx, "root", Space::Md, [red, error_text("note", "Wrong value")]).on_key(|_, _| Some(Device::Count))
    }
}

#[test]
fn the_danger_color_on_a_pressable_control_gives_it_away_but_not_on_a_page_that_hears_keys() {
    let mut h = Harness::new(Warned).size(300, 200);
    let report = h.explore(&Explore::new(1).steps(5)).unwrap();
    let suspects: Vec<&str> = report
        .warnings()
        .filter(|problem| problem.rule == Rule::UnmarkedDestructive)
        .filter_map(|problem| problem.node.as_ref().map(zelazo_ir::NodeKey::as_str))
        .collect();
    assert_eq!(suspects, ["red"]);
}

struct Trap;

impl App for Trap {
    type Msg = Device;

    fn update(&mut self, _: Device) -> Task<Device> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Device> {
        let swallows_tab = Element::new("indenter", Role::TextArea)
            .named("Indenter")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(120.0),
                    height: Dimension::Px(40.0),
                },
                ..LayoutStyle::default()
            })
            .on_key(|key, _| (key == zelazo_app::Key::Tab).then_some(Device::Count));
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "before", "Before").on_press(Device::Open), swallows_tab],
        )
    }
}

#[test]
fn a_control_that_keeps_the_focus_through_a_tab_is_a_keyboard_trap() {
    let mut h = Harness::new(Trap).size(300, 200);
    let report = h.explore(&Explore::new(1).steps(3)).unwrap();
    assert!(matches!(
        report.steps.first().map(|step| &step.action),
        Some(Action::TabTour { presses: 3 })
    ));
    let trap = report
        .errors()
        .find(|problem| problem.rule == Rule::KeyboardTrap)
        .unwrap_or_else(|| panic!("{}", report.summary()));
    assert_eq!(trap.node.as_ref().map(zelazo_ir::NodeKey::as_str), Some("indenter"));
}

#[test]
fn a_failure_shrinks_to_the_steps_it_needs_and_replays_from_json() {
    let plan = Explore::new(3).steps(150).blind_percent(0).deny("trap");
    let check = |page: &Page| {
        if page.count >= 3 {
            vec!["the count went to 3".to_owned()]
        } else {
            Vec::new()
        }
    };
    let build = || Harness::new(Page::default()).size(400, 300);
    let report = build().explore_checked(&plan, check).unwrap();
    let error = report.errors().next().unwrap().clone();
    assert!(report.steps.len() > 3, "{}", report.summary());

    let shrunk = zelazo_test::shrink_checked(build, &plan, &report.actions(), &error, check).unwrap();
    assert!(shrunk.reproduced);
    let adds = |steps: &[Action]| {
        steps
            .iter()
            .filter(|step| matches!(step, Action::Click { key } if key.as_str() == "add"))
            .count()
    };
    assert_eq!((shrunk.steps.len(), adds(&shrunk.steps)), (3, 3), "{:?}", shrunk.steps);

    let json = serde_json::to_string(&shrunk.steps).unwrap();
    let steps: Vec<Action> = serde_json::from_str(&json).unwrap();
    let again = build().replay_checked(&steps, &plan, check).unwrap();
    assert_eq!(
        again.errors().next().map(|found| (found.rule, found.step)),
        Some((Rule::App, Some(2)))
    );
}

/// A button whose label can be read until the pointer is on it.
struct Faint;

impl App for Faint {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let hovered = cx.is_hovered("faint");
        let button = button(cx, "faint", "Faint").on_press(()).map_node(|mut node| {
            node.style.fill = Some(if hovered { "#ffffff" } else { "#202020" }.into());
            node.style.foreground = Some("#ffffff".into());
            node
        });
        column(cx, "root", Space::Md, [button])
    }
}

#[test]
fn a_design_check_sees_what_is_hard_to_read_only_after_a_step() {
    let plan = Explore::new(1).steps(20).blind_percent(0).themes(Vec::new());
    let mut h = Harness::new(Faint).size(300, 200);
    let plain = h.explore(&plan).unwrap();
    assert!(plain.warnings().all(|problem| problem.rule != Rule::Design));

    let mut h = Harness::new(Faint).size(300, 200);
    assert_eq!(h.design_lints(&DesignFor::Desktop.into()).unwrap(), []);
    let report = h.explore(&plan.design(DesignFor::Desktop)).unwrap();
    assert!(report.passed(), "a warning: {}", report.summary());
    let found: Vec<_> = report
        .warnings()
        .filter(|problem| problem.rule == Rule::Design)
        .collect();
    assert_eq!(found.len(), 1, "{}", report.summary());
    assert!(found[0].step.is_some() && found[0].detail.contains("a contrast of 1.00"));
    assert!(!h.runtime().reduced_motion(), "the motion is back after the run");
}

struct OwnTokens;

impl App for OwnTokens {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let tab = button(cx, "tab", "Tab").on_press(()).map_node(|mut node| {
            node.style.fill = Some("color.tab".into());
            node
        });
        column(cx, "root", Space::Md, [tab])
    }
}

#[test]
fn an_application_with_a_theme_of_its_own_is_not_explored_in_the_stock_ones() {
    let theme = "format = 1\nname = \"own\"\nextends = \"dark\"\n[color]\ntab = \"#203040\"\n";
    let theme = zelazo_theme::load(theme).unwrap().theme;
    let mut h = Harness::new(OwnTokens).theme(theme).size(300, 200);
    let report = h.explore(&Explore::new(3).steps(400)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    let switches = |report: &zelazo_test::ExploreReport| {
        let themes = report.actions().into_iter();
        themes.filter(|action| matches!(action, Action::Theme { .. })).count()
    };
    assert_eq!(switches(&report), 0);

    let mut stock = Harness::new(Faint).size(300, 200);
    let report = stock.explore(&Explore::new(3).steps(400)).unwrap();
    assert!(switches(&report) > 0, "the stock themes take turns");
}

/// A jog button that runs while it is held, and one that hears only where the pointer goes up.
#[derive(Default)]
struct Jog {
    held: u32,
    let_go: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Jogged {
    Held,
    LetGo,
}

impl App for Jog {
    type Msg = Jogged;

    fn update(&mut self, msg: Jogged) -> Task<Jogged> {
        match msg {
            Jogged::Held => self.held += 1,
            Jogged::LetGo => self.let_go += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Jogged> {
        let knob = |key: &str| {
            Element::new(key, Role::Button)
                .named(key)
                .child(label(&format!("{key}-text"), key))
        };
        let forward = knob("forward").on_hold(|_| Some(Jogged::Held));
        let back = knob("back").on_pointer_up(Jogged::LetGo);
        column(cx, "root", Space::Md, [forward, back])
    }
}

#[test]
fn a_button_that_only_hears_a_hold_or_a_release_is_held_too() {
    let mut h = Harness::new(Jog::default()).size(300, 200);
    let report = h.explore(&Explore::new(3).steps(60)).unwrap();
    assert!(report.passed(), "{}", report.summary());
    assert_eq!(report.warnings().count(), 0, "{}", report.summary());
    assert!(
        h.app().held > 0 && h.app().let_go > 0,
        "{} holds, {} releases",
        h.app().held,
        h.app().let_go
    );
}
