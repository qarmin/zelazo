//! A view that remembers subtrees (`ViewCx::memo`) gives the same pixels, tree and behavior as the view built whole,
//! and every frame of it passes the harness's comparison of the kept layout and scene with the ones from scratch.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_raster_cpu::compare;
use zelazo_test::Harness;
use zelazo_widgets::{button, card, checkbox, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Tick,
    Press(usize),
    Check(usize, bool),
    More,
}

struct Board {
    remember: bool,
    tick: u64,
    cards: Vec<(u32, bool)>,
}

impl Board {
    fn new(remember: bool) -> Self {
        Self {
            remember,
            tick: 0,
            cards: vec![(0, false); 8],
        }
    }

    fn card(&self, cx: &ViewCx, index: usize) -> Element<Msg> {
        let (presses, checked) = self.cards.get(index).copied().unwrap_or_default();
        card(
            cx,
            &format!("card-{index}"),
            [
                Element::text(format!("card-{index}-title"), format!("card {index}: {presses}")),
                button(cx, &format!("press-{index}"), "Press").on_press(Msg::Press(index)),
                checkbox(cx, &format!("check-{index}"), "Checked", checked).on_toggle(move |on| Msg::Check(index, on)),
            ],
        )
    }
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Tick => self.tick += 1,
            Msg::Press(index) => {
                if let Some(card) = self.cards.get_mut(index) {
                    card.0 += 1;
                }
            }
            Msg::Check(index, on) => {
                if let Some(card) = self.cards.get_mut(index) {
                    card.1 = on;
                }
            }
            Msg::More => self.cards.push((0, false)),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let cards = (0..self.cards.len()).map(|index| {
            if self.remember {
                cx.memo(&format!("card-{index}"), &self.cards.get(index), || {
                    self.card(cx, index)
                })
            } else {
                self.card(cx, index)
            }
        });
        let cards = Element::container("cards")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: 8.0,
                overflow_y: Overflow::Scroll,
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(300.0),
                },
                ..LayoutStyle::default()
            })
            .with_children(cards);
        let top = [
            Element::text("tick", format!("tick {}", self.tick)),
            button(cx, "more", "More").on_press(Msg::More),
            cards,
        ];
        column(cx, "root", Space::Md, top)
    }
}

fn pair() -> (Harness<Board>, Harness<Board>) {
    (
        Harness::new(Board::new(false)).size(420, 480),
        Harness::new(Board::new(true)).size(420, 480),
    )
}

fn same(whole: &mut Harness<Board>, kept: &mut Harness<Board>, note: &str) {
    kept.assert_clean();
    whole.assert_clean();
    let frames = whole.frame().cloned().ok().zip(kept.frame().cloned().ok());
    let differing = frames
        .and_then(|(expected, got)| compare(&expected, &got, 0).ok())
        .map(|result| result.differing);
    assert_eq!(differing, Some(0), "{note}");
    assert_eq!(whole.tree_json().ok(), kept.tree_json().ok(), "{note}");
}

#[test]
fn remembered_cards_look_and_behave_like_cards_built_every_frame() {
    let (mut whole, mut kept) = pair();
    same(&mut whole, &mut kept, "first frame");
    let click = |h: &mut Harness<Board>, key: &str| assert!(h.click(key).is_ok(), "{key}");
    let steps: [(&str, &dyn Fn(&mut Harness<Board>)); 9] = [
        ("a tick", &|h| h.send(Msg::Tick)),
        ("a press inside a remembered card", &|h| click(h, "press-2")),
        ("a tick after it", &|h| h.send(Msg::Tick)),
        ("a checkbox", &|h| click(h, "check-1")),
        ("hover over a remembered button", &|h| {
            h.hover("press-0").unwrap();
        }),
        ("scrolling the cards", &|h| {
            h.scroll("cards", 0.0, 120.0).unwrap();
        }),
        ("one more card", &|h| click(h, "more")),
        ("a tick with the new card", &|h| h.send(Msg::Tick)),
        ("a press far down", &|h| h.send(Msg::Press(7))),
    ];
    for (note, step) in steps {
        step(&mut whole);
        step(&mut kept);
        same(&mut whole, &mut kept, note);
    }
    assert_eq!(whole.app().cards, kept.app().cards);
    assert_eq!(kept.app().cards.get(2), Some(&(1, false)));
    assert_eq!(kept.app().cards.get(1), Some(&(0, true)));
}

#[test]
fn a_tick_lays_out_and_paints_only_what_is_outside_the_remembered_cards() {
    let (_, mut kept) = pair();
    kept.frame().unwrap();
    kept.send(Msg::Tick);
    let before: Vec<_> = kept.shared_display_list().unwrap().commands.clone();
    kept.send(Msg::Tick);
    let after = kept.shared_display_list().unwrap();
    let shared = before
        .iter()
        .zip(&after.commands)
        .filter(|(before, after)| std::sync::Arc::ptr_eq(before, after))
        .count();
    // The same numbers are in `stats.json`, where a person or an agent sees that the frame cost little.
    let stats = kept.stats().unwrap();
    assert_eq!(stats.kept.kept_commands, shared);
    assert!(
        stats.kept.changed_nodes <= 6 && stats.kept.placed_nodes <= 6,
        "{:?} of {} nodes",
        stats.kept,
        stats.nodes
    );
    assert!(
        shared + 8 >= after.commands.len(),
        "{shared} of {} commands kept",
        after.commands.len()
    );
    kept.assert_clean();
}

#[test]
fn a_view_built_whole_still_tells_which_node_changed() {
    let (mut whole, _) = pair();
    whole.frame().unwrap();
    let first = whole.stats().unwrap().kept;
    assert_eq!((first.kept_commands, first.changed_nodes), (0, first.placed_nodes));
    whole.send(Msg::Tick);
    let stats = whole.stats().unwrap();
    assert_eq!(stats.kept.changed_nodes, 1, "the text of the tick, found by its digest");
    // All but the text and the thumb of the scroll bar, which is made anew for every frame.
    assert_eq!(stats.kept.kept_commands + 2, stats.scene.commands);
    // Nothing changed: no node is looked at and every command is the last frame's.
    whole.hover("tick").unwrap();
    let idle = whole.stats().unwrap();
    // The node that scrolls is always placed, since its offset is not in the tree.
    assert_eq!((idle.kept.changed_nodes, idle.kept.placed_nodes), (0, 1));
    assert_eq!(idle.kept.kept_commands + 1, idle.scene.commands);
    // One more card: the cards before it stay, only the new one and what comes after it are placed.
    whole.click("more").unwrap();
    let grown = whole.stats().unwrap();
    assert!(
        grown.kept.placed_nodes < grown.nodes / 2 && grown.kept.kept_commands + 12 > grown.scene.commands,
        "{:?} of {} nodes and {} commands",
        grown.kept,
        grown.nodes,
        grown.scene.commands
    );
}

#[test]
fn random_input_on_remembered_cards_gives_the_frames_of_cards_built_every_frame() {
    for seed in 1..=2_u64 {
        let (mut whole, mut kept) = pair();
        for round in 0..5 {
            assert_eq!(kept.monkey(seed * 10 + round, 60), Ok(()), "round {round}");
            assert_eq!(whole.monkey(seed * 10 + round, 60), Ok(()), "round {round}");
            kept.send(Msg::Tick);
            whole.send(Msg::Tick);
            same(&mut whole, &mut kept, &format!("seed {seed} round {round}"));
        }
        assert_eq!(whole.app().cards, kept.app().cards);
    }
}
