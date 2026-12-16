//! The tree assistive technologies get: the harness's tree as an AccessKit update.
#![cfg(feature = "accessibility")]

use accesskit::{Action, Role, Toggled};
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::WindowId;
use zelazo_shell::access::{node_id, tree_update};
use zelazo_test::Harness;
use zelazo_widgets::{button, checkbox, column, slider};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Check(bool),
    Level(f64),
}

struct Form;

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, _: Msg) -> Task<Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "form",
            zelazo_app::Space::Md,
            [
                button(cx, "save", "Save").on_press(Msg::Save),
                checkbox(cx, "news", "News", true).on_toggle(Msg::Check),
                slider("level", "Level", 30.0, 0.0..=100.0).on_change(Msg::Level),
            ],
        )
    }

    fn windows(&self) -> Vec<zelazo_app::WindowSpec> {
        vec![zelazo_app::WindowSpec::new(TOOLS, "Tools", 200, 100)]
    }

    fn window_view(&self, _: WindowId, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "tools",
            zelazo_app::Space::Md,
            [button(cx, "apply", "Apply").on_press(Msg::Save)],
        )
    }
}

const TOOLS: WindowId = WindowId(1);

#[test]
fn roles_names_states_actions_focus_and_physical_bounds_reach_the_reader() {
    let mut h = Harness::new(Form).size(400, 300).scale(2.0);
    h.focus("save").unwrap();
    let dump = h.tree().unwrap();
    let (update, keys) = tree_update(&dump, "Form");
    let node = |key: &str| {
        let id = node_id(&key.into());
        update
            .nodes
            .iter()
            .find(|(node, _)| *node == id)
            .map(|(_, node)| node.clone())
            .unwrap()
    };
    let save = node("save");
    assert_eq!((save.role(), save.label()), (Role::Button, Some("Save")));
    assert!(save.supports_action(Action::Click) && save.supports_action(Action::Focus));
    assert_eq!(update.focus, node_id(&"save".into()));
    let rect = dump.nodes.iter().find(|n| n.key.as_str() == "save").unwrap().rect;
    let bounds = save.bounds().unwrap();
    assert_eq!(
        (bounds.x0, bounds.y0),
        (f64::from(rect.x) * 2.0, f64::from(rect.y) * 2.0),
        "physical pixels"
    );
    let news = node("news");
    assert_eq!((news.role(), news.toggled()), (Role::CheckBox, Some(Toggled::True)));
    assert_eq!(node("level").numeric_value(), Some(30.0));
    assert_eq!(
        keys.get(&node_id(&"news".into())).map(zelazo_ir::NodeKey::as_str),
        Some("news")
    );
    assert_eq!(update.tree.map(|tree| tree.root), Some(accesskit::NodeId(0)));
    let (again, _) = tree_update(&h.tree().unwrap(), "Form");
    assert_eq!(again.nodes.len(), update.nodes.len());
    assert_eq!(
        again.nodes.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        update.nodes.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        "stable ids"
    );
}

#[test]
fn a_window_besides_the_main_one_gives_the_reader_its_own_tree() {
    let mut h = Harness::new(Form).size(400, 300);
    assert!(h.select_window(TOOLS));
    let (update, keys) = tree_update(&h.tree().unwrap(), "Tools");
    let window = update.nodes.iter().find(|(id, _)| *id == accesskit::NodeId(0)).unwrap();
    assert_eq!(window.1.label(), Some("Tools"));
    assert!(keys.values().any(|key| key.as_str() == "apply"));
    assert!(
        !keys.values().any(|key| key.as_str() == "save"),
        "the main window's nodes stay in its own tree"
    );
}

struct Notice;

impl App for Notice {
    type Msg = zelazo_widgets::SnackbarInput;

    fn update(&mut self, _: Self::Msg) -> Task<Self::Msg> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Self::Msg> {
        let mut snacks = zelazo_widgets::Snackbars::new("snacks");
        drop(snacks.show(zelazo_widgets::Snack::new("Saved")));
        Element::container("root").with_children(zelazo_widgets::snackbar(cx, &snacks, |input| input))
    }
}

#[test]
fn a_snack_is_a_status_the_reader_announces_politely() {
    let mut h = Harness::new(Notice).size(400, 300);
    let (update, _) = tree_update(&h.tree().unwrap(), "Notice");
    let id = node_id(&"snacks-snack".into());
    let (_, snack) = update.nodes.iter().find(|(node, _)| *node == id).unwrap();
    assert_eq!(
        (snack.role(), snack.label(), snack.live()),
        (Role::Status, Some("Saved"), Some(accesskit::Live::Polite))
    );
}
