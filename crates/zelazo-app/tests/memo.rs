//! A view with remembered subtrees must be the view built whole, and what it says stayed must really have stayed.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use zelazo_app::{App, Element, EventData, Runtime, Task, ViewCx};
use zelazo_ir::{LayoutStyle, Node, NodeKey, Role, Style, TreeChanges};
use zelazo_theme::Theme;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Tick,
    Bump(usize),
    Press(usize),
    Shuffle,
    Grow,
    Shrink,
    Hide(usize),
    Rename(usize),
}

/// A header that changes with every tick over sections that change only when they are bumped.
struct Page {
    remember: bool,
    tick: u64,
    sections: Vec<Section>,
    pressed: Vec<usize>,
    built: Arc<AtomicUsize>,
}

#[derive(Clone, Hash)]
struct Section {
    id: usize,
    version: u64,
    hidden: bool,
    name: String,
}

impl Page {
    fn new(remember: bool) -> Self {
        Self {
            remember,
            tick: 0,
            sections: (0..6)
                .map(|id| Section {
                    id,
                    version: 0,
                    hidden: false,
                    name: format!("section {id}"),
                })
                .collect(),
            pressed: Vec::new(),
            built: Arc::default(),
        }
    }

    fn section(&self, section: &Section) -> Element<Msg> {
        self.built.fetch_add(1, Ordering::Relaxed);
        let id = section.id;
        let rows = (0..3).map(move |row| {
            Element::new(format!("s{id}-row{row}"), Role::Button)
                .named(format!("row {row}"))
                .on_press(Msg::Press(id * 10 + row))
                .child(Element::text(
                    format!("s{id}-row{row}-label"),
                    format!("v{}", section.version),
                ))
        });
        let mut element = Element::container(format!("s{id}"))
            .on_double_press(Msg::Bump(id))
            .child(Element::text(format!("s{id}-title"), section.name.clone()))
            .with_children(rows);
        if id == 4 {
            // A handler its role never calls: reported every frame, built or not.
            element = element.child(Element::text(format!("s{id}-odd"), "odd").on_press(Msg::Tick));
        }
        if id == 2 {
            element = element.scroll_to(section.version, 12.0).layout(LayoutStyle {
                overflow_y: zelazo_ir::Overflow::Scroll,
                ..LayoutStyle::default()
            });
        }
        element
    }
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let count = self.sections.len();
        match msg {
            Msg::Tick => self.tick += 1,
            Msg::Bump(id) => {
                if let Some(section) = self.sections.iter_mut().find(|section| section.id == id) {
                    section.version += 1;
                }
            }
            Msg::Press(what) => self.pressed.push(what),
            Msg::Shuffle => self.sections.rotate_left(usize::from(count > 0)),
            Msg::Grow => self.sections.push(Section {
                id: 100 + count,
                version: 0,
                hidden: false,
                name: "new".to_owned(),
            }),
            Msg::Shrink => {
                self.sections.pop();
            }
            Msg::Hide(at) => {
                if let Some(section) = self.sections.get_mut(at % count.max(1)) {
                    section.hidden = !section.hidden;
                }
            }
            Msg::Rename(at) => {
                if let Some(section) = self.sections.get_mut(at % count.max(1)) {
                    section.name.push('!');
                }
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let sections = self.sections.iter().filter(|section| !section.hidden).map(|section| {
            if self.remember {
                cx.memo(&format!("section-{}", section.id), section, || self.section(section))
            } else {
                self.section(section)
            }
        });
        Element::container("page")
            .child(Element::text("tick", format!("tick {}", self.tick)))
            .child(Element::container("sections").with_children(sections))
            .child(Element::text("foot", "foot"))
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

fn key(text: &str) -> NodeKey {
    NodeKey::new(text)
}

/// Every handler of the tree answers the same in both runtimes.
fn same_handlers(plain: &Runtime<Page>, kept: &Runtime<Page>, note: &str) {
    // Not the same count: a key used twice is one handler in a view built whole and one per remembered subtree here.
    for (handler, _) in kept.handlers().iter() {
        assert!(plain.handlers().contains_key(handler), "{note} {handler:?}");
    }
    for (handler, plain) in plain.handlers().iter() {
        let kept = kept.handlers().get(handler);
        for data in [EventData::Press, EventData::DoublePress] {
            assert_eq!(
                Some(plain.call(&data)),
                kept.map(|kept| kept.call(&data)),
                "{note} {handler:?}"
            );
        }
    }
}

#[test]
fn a_view_with_remembered_subtrees_equals_the_view_built_whole_over_random_messages() {
    let mut kept_frames = 0;
    for seed in 1..=12_u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut plain = Runtime::with_inline_executor(Page::new(false));
        let mut kept = Runtime::with_inline_executor(Page::new(true));
        let mut last: Option<Node> = None;
        drop(kept.take_tree_changes());
        for step in 0..200 {
            let msg = match random.below(16) {
                0..=6 => Msg::Tick,
                7 | 8 => Msg::Bump(random.below(6)),
                9 => Msg::Shuffle,
                10 => Msg::Grow,
                11 => Msg::Shrink,
                12 => Msg::Hide(random.below(8)),
                13 => Msg::Rename(random.below(8)),
                _ => Msg::Press(random.below(60)),
            };
            let note = format!("seed {seed} step {step} {msg:?}");
            plain.send(msg.clone());
            kept.send(msg);
            assert_eq!(plain.node(), kept.node(), "{note}");
            assert_eq!(plain.view_diagnostics(), kept.view_diagnostics(), "{note}");
            same_handlers(&plain, &kept, &note);
            // What the runtime says stayed must be what a comparison of the two trees finds unchanged.
            let told = kept.take_tree_changes();
            if let (Some(last), TreeChanges::Nodes(told)) = (&last, &told) {
                kept_frames += 1;
                assert_eq!(told.len(), kept.node().count(), "{note}");
                let real = match TreeChanges::between(last, kept.node()) {
                    TreeChanges::Nodes(real) => real,
                    TreeChanges::None => vec![false; told.len()],
                    TreeChanges::All | TreeChanges::Spliced(_) => {
                        panic!("{note}: told the shape stayed, and it did not")
                    }
                };
                for (index, (told, real)) in told.iter().zip(real).enumerate() {
                    assert!(
                        *told || !real,
                        "{note}: node {index} changed and was said to have stayed"
                    );
                }
            }
            last = Some(kept.node().clone());
            // An event on a node of a remembered subtree still reaches the application.
            if random.below(5) == 0 {
                let target = key("s1-row1");
                assert_eq!(
                    plain.dispatch(&target, &EventData::Press).ok(),
                    kept.dispatch(&target, &EventData::Press).ok(),
                    "{note}"
                );
                assert_eq!(plain.app().pressed, kept.app().pressed, "{note}");
                last = None;
                drop(kept.take_tree_changes());
            }
        }
        let (whole, remembered) = (
            plain.app().built.load(Ordering::Relaxed),
            kept.app().built.load(Ordering::Relaxed),
        );
        assert!(remembered * 3 < whole, "built {remembered} sections of {whole}");
    }
    assert!(kept_frames > 500, "only {kept_frames} frames kept anything");
}

#[test]
fn a_tick_builds_no_section_and_says_which_nodes_stayed() {
    let mut runtime = Runtime::with_inline_executor(Page::new(true));
    let built = |runtime: &Runtime<Page>| runtime.app().built.load(Ordering::Relaxed);
    let before = built(&runtime);
    drop(runtime.take_tree_changes());
    runtime.send(Msg::Tick);
    assert_eq!(built(&runtime), before, "no section was built again");
    let TreeChanges::Nodes(changed) = runtime.take_tree_changes() else {
        panic!("the sections stayed where they were");
    };
    // page, tick, sections, then 6 sections of 8 nodes (one of them with one more), then the foot.
    let stayed = changed.iter().filter(|changed| !**changed).count();
    assert_eq!((changed.len(), stayed), (53, 49));
    assert_eq!(changed.get(..3), Some(&[true, true, true][..]));
    runtime.send(Msg::Bump(3));
    assert_eq!(built(&runtime), before + 1, "only the bumped section");
    assert!(matches!(runtime.take_tree_changes(), TreeChanges::Nodes(_)));
    assert_eq!(
        runtime.take_tree_changes(),
        TreeChanges::None,
        "nothing was built since"
    );
    // Moved sections are taken as they are, but no node is where it was.
    runtime.send(Msg::Shuffle);
    assert_eq!(built(&runtime), before + 1);
    assert_eq!(runtime.take_tree_changes(), TreeChanges::All);
}

#[test]
fn a_new_theme_and_a_change_set_from_outside_build_everything_again() {
    let mut runtime = Runtime::with_inline_executor(Page::new(true));
    let built = |runtime: &Runtime<Page>| runtime.app().built.load(Ordering::Relaxed);
    let before = built(&runtime);
    runtime.set_theme(Theme::light());
    assert_eq!(built(&runtime), before + 6);
    runtime
        .override_node(&key("s1-title"), serde_json::json!({"style": {"fill": "color.accent"}}))
        .unwrap();
    assert_eq!(built(&runtime), before + 12);
    let fill = |runtime: &Runtime<Page>| {
        runtime
            .node()
            .find(&key("s1-title"))
            .and_then(|node| node.style.fill.clone())
    };
    assert!(fill(&runtime).is_some());
    runtime.send(Msg::Tick);
    assert_eq!(built(&runtime), before + 12, "the change stays on the remembered node");
    assert!(fill(&runtime).is_some());
    assert!(runtime.reset_overrides(None));
    assert_eq!(fill(&runtime), None, "and goes when it is taken back");
    assert_eq!(
        runtime.node().find(&key("s1-title")).map(|node| &node.style),
        Some(&Style::default())
    );
}

struct Watching(Arc<AtomicUsize>, u64);

impl App for Watching {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.1 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let built = &self.0;
        let outer = cx.memo("outer", &0, || {
            built.fetch_add(1, Ordering::Relaxed);
            // A memo in a memo is built with it.
            Element::container("outer").child(cx.memo("inner", &0, || {
                built.fetch_add(10, Ordering::Relaxed);
                Element::text("inner", "inner")
            }))
        });
        let hovered = cx.memo("hovered", &0, || {
            built.fetch_add(100, Ordering::Relaxed);
            Element::text("hovered", if cx.is_hovered("hovered") { "over" } else { "away" })
        });
        let twice = |text: &str| {
            cx.memo("twice", &0, || {
                built.fetch_add(1000, Ordering::Relaxed);
                Element::text(format!("twice-{text}"), text.to_owned())
            })
        };
        Element::container("root")
            .child(Element::text("count", self.1.to_string()))
            .with_children([outer, hovered, twice("a"), twice("b")])
    }
}

#[test]
fn what_reads_the_pointer_or_shares_a_key_is_built_every_time() {
    let built = Arc::new(AtomicUsize::new(0));
    let mut runtime = Runtime::with_inline_executor(Watching(Arc::clone(&built), 0));
    let before = built.swap(0, Ordering::Relaxed);
    assert_eq!(before % 100, 11, "the first view is built once, with the inner memo");
    runtime.send(());
    assert_eq!(
        built.swap(0, Ordering::Relaxed),
        2100,
        "the pointer reader and both users of one key"
    );
    runtime.send(());
    assert_eq!(built.swap(0, Ordering::Relaxed), 2100);
    let found = ["inner", "hovered", "twice-a", "twice-b"]
        .into_iter()
        .filter(|name| runtime.node().find(&key(name)).is_some())
        .count();
    assert_eq!(found, 4);
}

/// Remembered buttons in places where their place in the view is not known.
struct Wrapped(Vec<&'static str>);

impl App for Wrapped {
    type Msg = &'static str;

    fn update(&mut self, msg: &'static str) -> Task<&'static str> {
        self.0.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<&'static str> {
        let button = |name: &'static str| {
            cx.memo(name, &0, || {
                Element::container(format!("{name}-box")).child(Element::new(name, Role::Button).on_press(name))
            })
        };
        // The parent's node is changed after it took the memo in.
        let mapped = Element::container("mapped")
            .child(button("under-map"))
            .map_node(|node| node.named("mapped"));
        // A memo made before another one and put into it.
        let early = button("early");
        let late = cx.memo("late", &0, move || {
            Element::container("late")
                .child(early)
                .child(Element::new("late-own", Role::Button).on_press("late-own"))
        });
        Element::container("root")
            .child(Element::text("count", self.0.len().to_string()))
            .with_children([mapped, late, button("plain")])
    }
}

#[test]
fn handlers_under_a_memo_reach_the_application_wherever_the_memo_ends_up() {
    let mut runtime = Runtime::with_inline_executor(Wrapped(Vec::new()));
    let names = ["under-map", "early", "late-own", "plain"];
    for round in 0..3 {
        for name in names {
            assert_eq!(
                runtime.dispatch(&key(name), &EventData::Press).ok(),
                Some(name),
                "round {round}"
            );
        }
        assert_eq!(runtime.handlers().len(), 4, "round {round}");
        assert!(runtime.view_diagnostics().is_empty(), "round {round}");
    }
    assert_eq!(runtime.app().0.len(), 12);
}

/// Counts its builds; each message changes what it shows.
struct Counted(Arc<AtomicUsize>, u64);

impl App for Counted {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.1 += 1;
        Task::none()
    }

    fn view(&self, _cx: &ViewCx) -> Element<()> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Element::text("count", self.1.to_string())
    }
}

#[test]
fn deferred_views_are_built_once_for_everything_asked_meanwhile() {
    let builds = Arc::new(AtomicUsize::new(0));
    let mut runtime = Runtime::with_inline_executor(Counted(Arc::clone(&builds), 0));
    assert_eq!(builds.load(Ordering::Relaxed), 1, "the first view");
    runtime.defer_views();
    for _ in 0..3 {
        runtime.send(());
    }
    runtime.set_theme(Theme::light());
    assert_eq!(builds.load(Ordering::Relaxed), 1, "nothing built while deferred");
    runtime.resume_views();
    assert_eq!(builds.load(Ordering::Relaxed), 2, "one build for all of it");
    assert!(
        format!("{:?}", runtime.node()).contains("\"3\""),
        "the view of all three messages"
    );
    runtime.resume_views();
    runtime.send(());
    assert_eq!(builds.load(Ordering::Relaxed), 3, "built at once again");
}
