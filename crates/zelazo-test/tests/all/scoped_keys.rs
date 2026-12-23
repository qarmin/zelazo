//! One view shown twice (`ViewCx::scoped`): it looks and behaves as the view whose keys were given a prefix by hand.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use zelazo_app::{App, Element, Key, Space, Task, ViewCx};
use zelazo_ir::{NodeKey, WritingDirection};
use zelazo_raster_cpu::compare;
use zelazo_test::Harness;
use zelazo_widgets::{
    DropdownInput, DropdownState, ElementExt, RangeInput, RangeState, button, column, dropdown, label, range_slider,
    row, text_input, virtual_list,
};

#[derive(Clone, Copy, Debug)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn scope(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keys {
    Scoped,
    ByHand,
}

#[derive(Clone, Debug)]
enum Msg {
    Filter(Side, String),
    Size(Side, DropdownInput),
    Price(Side, RangeInput),
    Press(Side),
    Down(Side),
}

#[derive(Clone)]
struct Pane {
    filter: String,
    size: DropdownState,
    price: RangeState,
    presses: u32,
    /// Counts the requests to scroll the list down.
    down: u64,
}

struct Panes {
    keys: Keys,
    /// How often the remembered parts were built.
    built: Arc<AtomicUsize>,
    left: Pane,
    right: Pane,
}

impl Panes {
    fn new(keys: Keys) -> Self {
        let pane = Pane {
            filter: String::new(),
            size: DropdownState::default(),
            price: RangeState::new(20.0, 60.0),
            presses: 0,
            down: 0,
        };
        Self {
            keys,
            built: Arc::default(),
            left: pane.clone(),
            right: pane,
        }
    }

    fn at(&mut self, side: Side) -> &mut Pane {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    fn pane(&self, cx: &ViewCx, side: Side) -> Element<Msg> {
        let pane = match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        };
        let k = |key: &str| match self.keys {
            Keys::Scoped => key.to_owned(),
            Keys::ByHand => format!("{}:{key}", side.scope()),
        };
        let (names, down) = (k("name"), k("down"));
        column(
            cx,
            &k("pane"),
            Space::Sm,
            [
                label(&k("filter-label"), "Filter").forward_focus(k("filter").as_str()),
                text_input(cx, &k("filter"), "Filter", pane.filter.clone())
                    .build()
                    .on_input(move |text| Msg::Filter(side, text)),
                dropdown(
                    cx,
                    &k("size"),
                    "Size",
                    &["Small", "Medium", "Large"].map(String::from),
                    pane.size,
                    160.0,
                    move |input| Msg::Size(side, input),
                ),
                range_slider(cx, &k("price"), "Price", &pane.price, 0.0..=100.0)
                    .thumb_names("From", "To")
                    .build(move |input| Msg::Price(side, input)),
                cx.memo(&k("presses"), &pane.presses, || {
                    self.built.fetch_add(1, Ordering::Relaxed);
                    button(cx, k("press"), format!("Pressed {}", pane.presses)).on_press(Msg::Press(side))
                }),
                button(cx, down, "Down").on_press(Msg::Down(side)),
                virtual_list(cx, k("files"), "Files", 200, 20.0)
                    .build(|i| label(&format!("{names}{i}"), format!("{} {i}", pane.filter)))
                    .scroll_to(pane.down, 400.0 * pane.down as f64)
                    .height(120.0),
            ],
        )
    }
}

impl App for Panes {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Filter(side, text) => self.at(side).filter = text,
            Msg::Size(side, input) => drop(self.at(side).size.apply(input)),
            Msg::Price(side, input) => drop(self.at(side).price.apply(input)),
            Msg::Press(side) => self.at(side).presses += 1,
            Msg::Down(side) => self.at(side).down += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let sides = [Side::Left, Side::Right].map(|side| match self.keys {
            Keys::Scoped => cx.scoped(side.scope(), |cx| self.pane(cx, side)),
            Keys::ByHand => self.pane(cx, side),
        });
        row(cx, "panes", Space::Md, sides)
    }
}

fn harness(keys: Keys) -> Harness<Panes> {
    Harness::new(Panes::new(keys)).size(560, 480)
}

fn same(scoped: &mut Harness<Panes>, by_hand: &mut Harness<Panes>, note: &str) {
    let trees = scoped.tree_json().ok().zip(by_hand.tree_json().ok());
    assert!(trees.is_some_and(|(got, expected)| got == expected), "{note}");
    let frames = scoped.frame().cloned().ok().zip(by_hand.frame().cloned().ok());
    let differing = frames.and_then(|(got, expected)| compare(&expected, &got, 0).ok());
    assert_eq!(differing.map(|result| result.differing), Some(0), "{note}");
}

#[test]
fn a_view_shown_twice_in_scopes_is_the_view_with_keys_prefixed_by_hand() {
    let (mut scoped, mut by_hand) = (harness(Keys::Scoped), harness(Keys::ByHand));
    same(&mut scoped, &mut by_hand, "first frame");
    let steps: [(&str, &dyn Fn(&mut Harness<Panes>)); 9] = [
        ("typing on the left", &|h| h.type_text("left:filter", "ab").unwrap()),
        ("a press in a remembered part", &|h| {
            h.click("right:press").unwrap();
        }),
        ("a label that hands the focus on", &|h| {
            h.click("right:filter-label").unwrap();
        }),
        ("a list scrolled", &|h| {
            h.scroll("left:files", 0.0, 900.0).unwrap();
        }),
        ("a list asked to scroll", &|h| {
            h.click("right:down").unwrap();
        }),
        ("a popup", &|h| {
            h.click("left:size-trigger").unwrap();
        }),
        ("the pointer over an option", &|h| {
            h.hover("left:size-option-1").unwrap();
        }),
        ("an option taken", &|h| {
            h.click("left:size-option-1").unwrap();
        }),
        ("the thumb with the focus", &|h| {
            h.focus("right:price-high").unwrap();
            h.key(Key::Left).unwrap();
        }),
    ];
    for (note, step) in steps {
        step(&mut scoped);
        step(&mut by_hand);
        same(&mut scoped, &mut by_hand, note);
        scoped.assert_clean();
    }
    let Panes { left, right, .. } = scoped.app();
    assert_eq!((left.filter.as_str(), right.filter.as_str()), ("ab", ""));
    assert_eq!((left.presses, right.presses), (0, 1));
    assert!(left.size.selected.is_some() && right.size.selected.is_none());
    assert!(right.price.high < 60.0 && left.price.high.to_bits() == 60_f64.to_bits());
}

#[test]
fn a_part_remembered_in_a_scope_is_not_built_again_until_it_changes() {
    let mut h = harness(Keys::Scoped);
    let built = Arc::clone(&h.app().built);
    h.tree().unwrap();
    h.type_text("left:filter", "a").unwrap();
    h.tree().unwrap();
    let before = built.load(Ordering::Relaxed);
    h.type_text("left:filter", "b").unwrap();
    h.scroll("right:files", 0.0, 300.0).unwrap();
    h.tree().unwrap();
    assert_eq!(built.load(Ordering::Relaxed), before);
    h.click("right:press").unwrap();
    h.tree().unwrap();
    assert_eq!(built.load(Ordering::Relaxed), before + 1, "the right one alone");
    assert_eq!(h.text("right:press-label").as_deref(), Some("Pressed 1"));
}

#[test]
fn random_input_on_a_scoped_view_gives_the_frames_of_the_one_prefixed_by_hand() {
    for seed in 1..=2 {
        let (mut scoped, mut by_hand) = (harness(Keys::Scoped), harness(Keys::ByHand));
        for round in 0..3 {
            assert_eq!(scoped.monkey(seed * 10 + round, 50), Ok(()));
            assert_eq!(by_hand.monkey(seed * 10 + round, 50), Ok(()));
            same(&mut scoped, &mut by_hand, &format!("seed {seed} round {round}"));
        }
    }
}

/// What the context says of the focus and the keys, in the window, in a scope and in a scope of that one.
struct Asks;

impl Asks {
    fn seen(cx: &ViewCx) -> Element<()> {
        let focused = cx.focused().map_or("nothing", |focus| focus.key).to_owned();
        let ring = cx.shows_focus_on("field");
        Element::container("part")
            .child(button(cx, "field", "Field").on_press(()))
            .child(label("seen", format!("{focused} {ring} {}", cx.key("field").as_str())))
    }
}

impl App for Asks {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::focus(NodeKey::scoped("a:b", "field"))
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        column(
            cx,
            "page",
            Space::Md,
            [
                Self::seen(cx),
                cx.scoped("a", |cx| {
                    let inner = cx.directed(WritingDirection::Rtl, |cx| cx.scoped("b", Self::seen));
                    Element::container("outer").child(Self::seen(cx)).child(inner)
                }),
            ],
        )
    }
}

#[test]
fn a_scope_hears_only_of_the_focus_in_it_by_the_key_the_node_was_built_with() {
    let mut h = Harness::new(Asks).size(400, 400);
    let seen = |h: &mut Harness<Asks>| {
        h.tree().unwrap();
        ["seen", "a:seen", "a:b:seen"].map(|key| h.text(key).unwrap())
    };
    h.focus("field").unwrap();
    assert_eq!(
        seen(&mut h),
        ["field true field", "nothing false a:field", "nothing false a:b:field"],
        "the field outside is not the one of the same name inside"
    );
    h.focus("a:field").unwrap();
    assert_eq!(seen(&mut h)[1], "field true a:field");
    assert_eq!(seen(&mut h)[2], "nothing false a:b:field");
    h.click("field").unwrap();
    assert_eq!(
        seen(&mut h),
        ["a:b:field false field", "b:field false a:field", "field true a:b:field"],
        "`Task::focus` by the whole key; from outside a node goes by it"
    );
    h.assert_clean();
}
