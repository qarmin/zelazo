//! A drag that ends without a release, by Escape or by a finger the system took away, leaves things as before it.

use zelazo_app::{App, Element, Hold, Key, Modifiers, PointerButton, Space, Task, ViewCx};
use zelazo_test::{Harness, KeyOutcome};
use zelazo_widgets::{
    DockInput, DockNode, DockState, FloatingWindows, NumberInput, NumberSpec, NumberState, ReorderInput, ReorderRow,
    ReorderState, Split, TableColumn, TableInput, TableState, WindowInput, column, dock, drag_value, floating_windows,
    label, muted, reorder_list, table,
};

const LAYERS: [&str; 3] = ["sky", "hills", "trees"];
const ROW: f32 = 30.0;
const AREA: (f32, f32) = (500.0, 200.0);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Reorder(ReorderInput),
    Dock(DockInput),
    Number(NumberInput),
    Table(TableInput),
    Window(WindowInput),
}

struct Page {
    layers: ReorderState,
    moved: usize,
    dock: DockState,
    number: NumberState,
    spec: NumberSpec,
    table: TableState,
    windows: FloatingWindows,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Reorder(input) => self.moved += usize::from(self.layers.apply(input, ROW, LAYERS.len()).is_some()),
            Msg::Dock(input) => self.dock.apply(input),
            Msg::Number(input) => drop(self.number.apply(input, &self.spec)),
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::Window(input) => self.windows.apply(input),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let rows = LAYERS.map(|name| ReorderRow {
            id: name.to_owned(),
            name: name.to_owned(),
            content: label(&format!("{name}-text"), name),
        });
        let panel = |panel: &str| muted(&format!("{panel}-body"), panel.to_owned());
        let parts = [
            reorder_list(cx, "layers", "Layers", ROW, rows, &self.layers, Msg::Reorder),
            dock(cx, "dock", &self.dock, (500.0, 150.0), str::to_owned, panel, Msg::Dock),
            drag_value(cx, "number", "Number", &self.number, &self.spec).build(Msg::Number),
            table(cx, "files", "Files", &self.table.columns, 3, 100.0)
                .order(&self.table.order)
                .reorderable(true)
                .build(|row, column| format!("{row}:{column}"), Msg::Table),
            floating_windows(
                cx,
                "desk",
                &self.windows,
                AREA,
                str::to_owned,
                |key| label(&format!("{key}-in"), "A window"),
                Msg::Window,
            ),
        ];
        column(cx, "page", Space::Sm, parts)
    }
}

fn page() -> Harness<Page> {
    let mut windows = FloatingWindows::default();
    windows.open("tool", 200.0);
    let tabs = |panel: &str| DockNode::tabs([panel]);
    let mut h = Harness::new(Page {
        layers: ReorderState::default(),
        moved: 0,
        dock: DockState::new(DockNode::split(Split::Horizontal, 0.5, tabs("left"), tabs("right"))),
        number: NumberState::new(20.0),
        spec: NumberSpec::new(0.0..=100.0).speed(1.0),
        table: TableState::new(
            [("name", 160.0), ("size", 80.0), ("kind", 100.0)]
                .map(|(key, width)| TableColumn::new(key, key, width))
                .into(),
        ),
        windows,
    })
    .size(520, 700);
    h.settle();
    h
}

/// What a drag may change, as one line to compare.
fn state(h: &Harness<Page>) -> String {
    let Page {
        layers,
        moved,
        dock,
        number,
        table,
        windows,
        ..
    } = h.app();
    let window = windows
        .get("tool")
        .map(|window| (window.x, window.y, window.width, window.height));
    format!(
        "{} {moved} {:?} {:?} {} {} {:?} {:?} {:?} {window:?}",
        layers.is_dragging(),
        dock.dragging,
        dock.root,
        number.value,
        number.is_dragging(),
        table.order,
        table.sort,
        table.columns.iter().map(|column| column.width).collect::<Vec<_>>(),
    )
}

/// The nodes that are dragged, and how far.
const DRAGS: [(&str, f32, f32); 8] = [
    ("dock-divider-", 40.0, 0.0),
    ("files-resize-size", 40.0, 0.0),
    ("layers-grip-sky", 0.0, 50.0),
    ("dock-tab-left", 300.0, 40.0),
    ("number", 30.0, 0.0),
    ("files-head-name", 200.0, 0.0),
    ("desk-tool-title", 40.0, 30.0),
    ("desk-tool-resize-bottom-right", 60.0, 40.0),
];

fn dragged(h: &mut Harness<Page>, (key, dx, dy): (&str, f32, f32)) {
    let rect = h.rect(key).expect("the dragged node");
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    h.press_down((x, y)).expect("a press");
    h.drag_to(x + dx / 2.0, y + dy / 2.0).expect("a drag");
    h.drag_to(x + dx, y + dy).expect("a drag");
    h.frame().expect("a frame");
}

fn left_as_before(give_up: impl Fn(&mut Harness<Page>)) {
    let mut kept = Vec::new();
    for drag in DRAGS {
        let mut h = page();
        let before = state(&h);
        dragged(&mut h, drag);
        assert_ne!(state(&h), before, "{} is dragged", drag.0);
        give_up(&mut h);
        h.frame().expect("a frame");
        // The hand is still down and moves on.
        h.drag_to(250.0, 90.0).expect("a move");
        h.release((250.0, 90.0)).expect("a release");
        h.frame().expect("a frame");
        if state(&h) != before {
            kept.push(format!("{}: {before} -> {}", drag.0, state(&h)));
        }
        h.assert_clean();
    }
    assert!(kept.is_empty(), "{kept:#?}");
}

#[test]
fn escape_takes_a_drag_back() {
    left_as_before(|h| {
        h.key(Key::Escape).expect("a key");
    });
}

#[test]
fn a_finger_that_is_taken_away_takes_its_drag_back() {
    left_as_before(|h| h.cancel_press());
}

#[test]
fn a_header_pressed_after_a_drag_that_was_taken_back_sorts() {
    let mut h = page();
    dragged(&mut h, ("files-head-name", 200.0, 0.0));
    h.cancel_press();
    h.frame().unwrap();
    let rect = h.rect("files-head-size").unwrap();
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    h.press_down((x, y)).unwrap();
    h.drag_to(x + 1.0, y).unwrap();
    h.release((x + 1.0, y)).unwrap();
    assert_eq!(h.app().table.sort.map(|(column, _)| column), Some(1));
}

#[derive(Default)]
struct Card(Vec<&'static str>);

impl App for Card {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<&'static str> {
        let card = label("card", "Card").role(zelazo_ir::Role::Button);
        Element::container("root").child(
            card.on_hold(|hold| match hold {
                Hold::Started => Some("lifted"),
                Hold::Repeat(_) => None,
                Hold::Released => Some("let go"),
            })
            .on_press("pressed")
            .on_drop(|_| "dropped"),
        )
    }
}

#[test]
fn a_node_held_before_it_is_dragged_hears_where_it_is_dropped() {
    let mut h = Harness::new(Card::default()).size(300, 200);
    h.press_down("card").unwrap();
    h.advance(600);
    h.drag_to(100.0, 100.0).unwrap();
    h.release((100.0, 100.0)).unwrap();
    assert_eq!(h.app().0, ["lifted", "let go", "dropped"]);
    h.press_down("card").unwrap();
    h.advance(600);
    h.release("card").unwrap();
    assert_eq!(h.app().0[3..], ["lifted", "let go"], "a hold is no click");
}

struct Canvas(Vec<&'static str>, bool);

impl App for Canvas {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<&'static str> {
        let canvas = label("canvas", "Canvas")
            .role(zelazo_ir::Role::Canvas)
            .pressed_by(PointerButton::Secondary)
            .on_pointer_down(|_| "down")
            .on_drag(|_| "drag")
            .on_drop(|_| "drop")
            .on_pointer_up("up")
            .on_key(|key, _| (key == Key::Escape).then_some("escape"));
        let canvas = if self.1 {
            canvas.on_drag_cancel("cancel")
        } else {
            canvas
        };
        Element::container("root").child(canvas)
    }
}

/// What a press of `button`, a move when it `moves`, Escape, another move and the release tell.
fn escaped(button: PointerButton, moves: bool) -> (KeyOutcome<&'static str>, Vec<&'static str>) {
    let mut h = Harness::new(Canvas(Vec::new(), true)).size(300, 200);
    h.focus("canvas").expect("the focus");
    h.button_down("canvas", button, Modifiers::NONE).expect("a press");
    if moves {
        h.drag_to(100.0, 100.0).expect("a drag");
    }
    let outcome = h.press_key(Key::Escape, Modifiers::NONE).expect("a key");
    h.drag_to(120.0, 100.0).expect("a move");
    h.button_up((120.0, 100.0), button).expect("a release");
    (outcome, h.app().0.clone())
}

#[test]
fn a_drag_taken_back_is_told_after_the_press_ended_and_nothing_follows() {
    for button in [PointerButton::Primary, PointerButton::Secondary] {
        let taken_back = (KeyOutcome::Message("cancel"), vec!["down", "drag", "up", "cancel"]);
        assert_eq!(escaped(button, true), taken_back, "{button:?}");
        let (outcome, mut seen) = escaped(button, false);
        assert_eq!(outcome, KeyOutcome::Message("escape"), "nothing was dragged yet");
        seen.sort_unstable();
        assert_eq!(seen, ["down", "drag", "drop", "escape", "up"], "{button:?}");
    }
}

#[test]
fn escape_belongs_to_the_keys_of_a_node_that_takes_no_drag_back() {
    let mut h = Harness::new(Canvas(Vec::new(), false)).size(300, 200);
    h.focus("canvas").unwrap();
    h.press_down("canvas").unwrap();
    h.drag_to(100.0, 100.0).unwrap();
    h.key(Key::Escape).unwrap();
    h.cancel_press();
    assert_eq!(h.app().0, ["down", "drag", "escape", "up"]);
}
