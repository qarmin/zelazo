//! The tree assistive technologies get: the harness's tree as an AccessKit update.
#![cfg(feature = "accessibility")]

use accesskit::{Action, ActionData, Invalid, Role, Toggled};
use zelazo_app::{App, Element, Key, Task, ViewCx};
use zelazo_ir::WindowId;
use zelazo_shell::access::{NumberStep, node_id, set_value, step, tree_update};
use zelazo_test::Harness;
use zelazo_widgets::{
    ComboInput, ComboOptions, ComboState, DropdownInput, DropdownState, ElementExt, MenuItem, NumberInput, NumberSpec,
    NumberState, SpinBoxState, SpinInput, button, checkbox, column, combo_box, context_menu, drag_value, dropdown,
    slider, spin_box, text_input, with_tooltip,
};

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
                button(cx, "save", "Save").on_press(Msg::Save).access_key('s'),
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

struct Columns;

impl App for Columns {
    type Msg = usize;

    fn update(&mut self, _: usize) -> Task<usize> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<usize> {
        let items = [
            MenuItem::new("Size").checked(true),
            MenuItem::new("Date").checked(false),
            MenuItem::new("Reset"),
        ];
        Element::container("root").child(context_menu(cx, "menu", (0.0, 0.0), items, |index| index, 99))
    }
}

#[test]
fn a_menu_item_that_switches_something_says_whether_it_is_on() {
    let mut h = Harness::new(Columns).size(400, 300);
    let said = ["menu-item-0", "menu-item-1", "menu-item-2"].map(|key| {
        let node = reader_node(&mut h, key);
        (node.role(), node.toggled())
    });
    assert_eq!(
        said,
        [
            (Role::MenuItemCheckBox, Some(Toggled::True)),
            (Role::MenuItemCheckBox, Some(Toggled::False)),
            (Role::MenuItem, None),
        ]
    );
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
    assert_eq!((save.access_key(), node("news").access_key()), (Some("s"), None));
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

struct Volume {
    level: f64,
    locked: bool,
}

impl App for Volume {
    type Msg = f64;

    fn update(&mut self, level: f64) -> Task<f64> {
        self.level = level;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<f64> {
        let level = slider("level", "Level", self.level, 0.0..=100.0)
            .step(5.0)
            .disabled(self.locked)
            .on_change(|level| level);
        column(
            cx,
            "page",
            zelazo_app::Space::Md,
            [
                with_tooltip(cx, "level", level, "How loud the music plays"),
                text_input(cx, "code", "Code", "12")
                    .invalid(true)
                    .build()
                    .on_input(|_| 0.0),
            ],
        )
    }
}

fn reader_node<A: App>(h: &mut Harness<A>, key: &str) -> accesskit::Node {
    let (update, _) = tree_update(&h.tree().expect("a tree"), "Volume");
    let id = node_id(&key.into());
    let found = update.nodes.into_iter().find(|(node, _)| *node == id);
    found.expect("the node is in the tree").1
}

#[test]
fn a_reader_hears_the_tooltip_and_that_a_field_is_invalid() {
    let mut h = Harness::new(Volume {
        level: 30.0,
        locked: false,
    })
    .size(400, 300);
    assert_eq!(
        reader_node(&mut h, "level").description(),
        Some("How loud the music plays")
    );
    assert_eq!(reader_node(&mut h, "code").invalid(), Some(Invalid::True));
    assert_eq!(reader_node(&mut h, "level").invalid(), None);
}

#[test]
fn a_reader_steps_a_slider_and_is_not_offered_it_while_disabled() {
    let mut h = Harness::new(Volume {
        level: 30.0,
        locked: false,
    })
    .size(400, 300);
    let level = reader_node(&mut h, "level");
    assert!(level.supports_action(Action::Increment) && level.supports_action(Action::Decrement));
    assert!(!reader_node(&mut h, "code").supports_action(Action::Increment));
    step(&mut h, &"level".into(), NumberStep::Increment).unwrap();
    assert_eq!(h.app().level, 35.0);
    step(&mut h, &"level".into(), NumberStep::Decrement).unwrap();
    step(&mut h, &"level".into(), NumberStep::Decrement).unwrap();
    assert_eq!(reader_node(&mut h, "level").numeric_value(), Some(25.0));
    let mut locked = Harness::new(Volume {
        level: 30.0,
        locked: true,
    })
    .size(400, 300);
    assert!(!reader_node(&mut locked, "level").supports_action(Action::Increment));
}

struct Cities {
    options: ComboOptions,
    city: ComboState,
}

impl App for Cities {
    type Msg = ComboInput;

    fn update(&mut self, input: ComboInput) -> Task<ComboInput> {
        self.city.apply(input, &self.options);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ComboInput> {
        combo_box(cx, "city", "City", &self.options, &self.city).build(|input| input)
    }
}

#[test]
fn a_combo_box_says_whether_its_list_is_open_and_which_option_the_arrows_marked() {
    let mut h = Harness::new(Cities {
        options: ComboOptions::new(["Gdynia", "Opole"]),
        city: ComboState::default(),
    })
    .size(300, 200);
    let field = |h: &mut Harness<Cities>| {
        let (update, _) = tree_update(&h.tree().unwrap(), "Cities");
        let id = node_id(&"city".into());
        update.nodes.into_iter().find(|(node, _)| *node == id).unwrap().1
    };
    let closed = field(&mut h);
    assert_eq!(
        (closed.role(), closed.is_expanded(), closed.active_descendant()),
        (Role::EditableComboBox, Some(false), None)
    );
    h.focus("city").unwrap();
    h.key(Key::Down).unwrap();
    h.key(Key::Up).unwrap();
    let open = field(&mut h);
    assert_eq!(open.is_expanded(), Some(true));
    assert_eq!(open.active_descendant(), Some(node_id(&"city-option-1".into())));
}

struct Size(DropdownState);

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

impl App for Size {
    type Msg = DropdownInput;

    fn update(&mut self, input: DropdownInput) -> Task<DropdownInput> {
        self.0.apply(input, &SIZES);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<DropdownInput> {
        dropdown(cx, "size", "Size", &SIZES, &self.0, 160.0, |input| input)
    }
}

#[test]
fn an_open_dropdown_says_which_option_the_keys_are_at() {
    let mut h = Harness::new(Size(DropdownState {
        selected: Some(1),
        ..DropdownState::default()
    }))
    .size(300, 200);
    let at = |h: &mut Harness<Size>| {
        let (update, _) = tree_update(&h.tree().unwrap(), "Size");
        let id = node_id(&"size-trigger".into());
        let trigger = update.nodes.into_iter().find(|(node, _)| *node == id).unwrap().1;
        (trigger.is_expanded(), trigger.active_descendant())
    };
    let option = |index: usize| Some(node_id(&format!("size-option-{index}").as_str().into()));
    h.focus("size-trigger").unwrap();
    assert_eq!(at(&mut h), (Some(false), None));
    h.key(Key::Enter).unwrap();
    assert_eq!(at(&mut h), (Some(true), option(1)));
    h.key(Key::Down).unwrap();
    assert_eq!(at(&mut h), (Some(true), option(2)));
}

struct Numbers {
    copies: SpinBoxState,
    angle: NumberState,
    spec: NumberSpec,
    note: String,
}

#[derive(Clone, Debug, PartialEq)]
enum NumbersMsg {
    Copies(SpinInput),
    Angle(NumberInput),
    Note(String),
}

impl App for Numbers {
    type Msg = NumbersMsg;

    fn update(&mut self, msg: NumbersMsg) -> Task<NumbersMsg> {
        match msg {
            NumbersMsg::Copies(input) => drop(self.copies.apply(input, &(1..=9), 2)),
            NumbersMsg::Angle(input) => drop(self.angle.apply(input, &self.spec)),
            NumbersMsg::Note(note) => self.note = note,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<NumbersMsg> {
        column(
            cx,
            "page",
            zelazo_app::Space::Md,
            [
                spin_box(cx, "copies", "Copies", &self.copies, 1..=9).build(NumbersMsg::Copies),
                drag_value(cx, "angle", "Angle", &self.angle, &self.spec).build(NumbersMsg::Angle),
                text_input(cx, "note", "Note", self.note.clone())
                    .build()
                    .on_input(NumbersMsg::Note),
            ],
        )
    }
}

#[test]
fn a_reader_hears_the_range_of_a_number_and_sets_it_outright() {
    let mut h = Harness::new(Numbers {
        copies: SpinBoxState::new(3),
        angle: NumberState::new(0.5),
        spec: NumberSpec::new(0.0..=f64::INFINITY).step(0.5),
        note: "old".to_owned(),
    })
    .size(400, 300);
    let node = |h: &mut Harness<Numbers>, key: &str| {
        let (update, _) = tree_update(&h.tree().unwrap(), "Numbers");
        let id = node_id(&key.into());
        update.nodes.into_iter().find(|(node, _)| *node == id).unwrap().1
    };
    let copies = node(&mut h, "copies-field");
    assert_eq!((copies.role(), copies.numeric_value()), (Role::SpinButton, Some(3.0)));
    assert_eq!(
        (copies.min_numeric_value(), copies.max_numeric_value()),
        (Some(1.0), Some(9.0))
    );
    assert!(copies.supports_action(Action::SetValue) && copies.supports_action(Action::Increment));
    let angle = node(&mut h, "angle");
    assert_eq!(
        (
            angle.min_numeric_value(),
            angle.max_numeric_value(),
            angle.numeric_value_step()
        ),
        (Some(0.0), None, Some(0.5))
    );
    assert!(!node(&mut h, "copies").supports_action(Action::SetValue));

    step(&mut h, &"copies-field".into(), NumberStep::Increment).unwrap();
    assert_eq!(h.app().copies.value, 5);
    set_value(&mut h, &"copies-field".into(), ActionData::Value("8".into())).unwrap();
    assert_eq!(h.app().copies.value, 8);
    set_value(&mut h, &"angle".into(), ActionData::NumericValue(12.5)).unwrap();
    assert_eq!(h.app().angle.value, 12.5);
    set_value(&mut h, &"angle".into(), ActionData::NumericValue(f64::NAN)).unwrap();
    set_value(&mut h, &"angle".into(), ActionData::Value("many".into())).unwrap();
    assert_eq!(h.app().angle.value, 12.5, "not a number");
    set_value(&mut h, &"note".into(), ActionData::Value("new".into())).unwrap();
    assert_eq!(h.app().note, "new");
}

struct Login;

impl App for Login {
    type Msg = String;

    fn update(&mut self, _: String) -> Task<String> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<String> {
        text_input(cx, "secret", "Password", "żółw12")
            .masked(true)
            .build()
            .on_input(|text| text)
    }
}

#[test]
fn a_reader_learns_the_length_of_a_password_and_not_its_text() {
    let mut h = Harness::new(Login).size(300, 100);
    let (update, _) = tree_update(&h.tree().unwrap(), "Login");
    assert!(!format!("{update:?}").contains("żółw12"));
    let (_, field) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id(&"secret".into()))
        .unwrap();
    assert_eq!(field.role(), Role::PasswordInput);
    assert_eq!(field.value().map(|value| value.chars().count()), Some(6));
    assert!(field.supports_action(Action::SetValue), "it can still be filled in");
}

struct Folded;

impl App for Folded {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let hidden = Element::container("hidden")
            .map_node(|mut node| {
                node.layout.display = zelazo_ir::Display::Hidden;
                node
            })
            .child(button(cx, "inside", "Inside").on_press(()));
        Element::container("root")
            .child(hidden)
            .child(button(cx, "beside", "Beside").on_press(()))
    }
}

#[test]
fn every_child_the_reader_is_told_of_is_in_the_tree() {
    let mut h = Harness::new(Folded).size(200, 100);
    let (update, _) = tree_update(&h.tree().unwrap(), "Folded");
    let known: Vec<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(known.contains(&node_id(&"beside".into())) && !known.contains(&node_id(&"hidden".into())));
    for (_, node) in &update.nodes {
        assert!(node.children().iter().all(|child| known.contains(child)));
    }
}
