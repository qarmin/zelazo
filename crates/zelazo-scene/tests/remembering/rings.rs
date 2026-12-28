use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{
    Dimension, Display, Edges, FlexDirection, FocusRing, Interaction, LayoutStyle, Node, NodeKey, Overflow, Size,
    Style, tokens::radius,
};
use zelazo_scene::Part;
use zelazo_theme::Theme;

use crate::Frames;

fn boxed(key: &str, (width, height): (f32, f32), overflow: Overflow) -> Node {
    Node::container(key).layout(LayoutStyle {
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        direction: FlexDirection::Column,
        overflow_x: overflow,
        overflow_y: overflow,
        shrink: 0.0,
        ..LayoutStyle::default()
    })
}

fn row(key: &str) -> Node {
    boxed(key, (180.0, 40.0), Overflow::Visible).style(Style {
        fill: Some("color.surface".into()),
        ..Style::default()
    })
}

/// A scrolling page of `above` rows, a list that paints nothing itself but clips three rows, and rows below it.
fn page(above: usize, list_overflow: Overflow) -> Node {
    let list = boxed("list", (180.0, 60.0), list_overflow).with_children((0..3).map(|n| row(&format!("item-{n}"))));
    let rows = |name: &'static str, count: usize| (0..count).map(move |n| row(&format!("{name}-{n}")));
    Node::container("root").child(
        boxed("page", (200.0, 120.0), Overflow::Scroll)
            .with_children(rows("above", above).chain([list]).chain(rows("below", 9))),
    )
}

fn focus(key: &str) -> Interaction {
    Interaction {
        focus: Some(NodeKey::new(key)),
        focus_visible: true,
        ..Interaction::default()
    }
}

fn drawn(frames: &Frames) -> Vec<(String, Part)> {
    let scene = frames.shown.as_ref().expect("a frame was built");
    let named = |command: &Arc<zelazo_scene::Command>| (command.key.as_str().to_owned(), command.part);
    scene.list.commands.iter().map(named).collect()
}

fn position(drawn: &[(String, Part)], key: &str, part: Part) -> usize {
    let found = drawn.iter().position(|(other, of)| other == key && *of == part);
    found.unwrap_or_else(|| panic!("{key} {part:?} is not in {drawn:?}"))
}

#[test]
fn the_ring_of_a_box_that_clips_goes_over_its_content_and_under_the_scroll_bars() {
    let theme = Arc::new(Theme::dark());
    let scroll = BTreeMap::new();
    let mut frames = Frames::new();
    drop(frames.frame(page(1, Overflow::Scroll), &theme, &focus("list"), &scroll, "scrolls"));
    let over = drawn(&frames);
    let ring = position(&over, "list", Part::Focus);
    assert_eq!(ring, position(&over, "item-1", Part::Fill) + 1, "{over:?}");
    assert_eq!(ring + 1, position(&over, "list", Part::VerticalScrollBar), "{over:?}");
    assert!(ring < position(&over, "below-0", Part::Fill), "{over:?}");

    drop(frames.frame(page(1, Overflow::Visible), &theme, &focus("list"), &scroll, "shows"));
    let under = drawn(&frames);
    assert!(
        position(&under, "list", Part::Focus) < position(&under, "item-0", Part::Fill),
        "a box that does not clip keeps its ring under what stands out of it: {under:?}"
    );
}

#[test]
fn a_ring_over_the_content_follows_its_box_out_of_sight_and_among_rows_that_come_and_go() {
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    let rings = |frames: &Frames| {
        let is_ring = |(_, part): &&(String, Part)| *part == Part::Focus;
        drawn(frames).iter().filter(is_ring).count()
    };
    let at = |offset: f64| BTreeMap::from([(NodeKey::new("page"), (0.0, offset))]);
    let clipped = |above: usize| page(above, Overflow::Clip);
    let steps = [
        (1, 0.0, "list", 1),
        (1, 20.0, "list", 1),
        (1, 200.0, "list", 0),
        (1, 210.0, "list", 0),
        (1, 10.0, "list", 1),
        (2, 10.0, "list", 1),
        (0, 0.0, "list", 1),
        (3, 60.0, "list", 1),
        (3, 60.0, "page", 1),
        (3, 60.0, "list", 1),
        (3, 60.0, "item-0", 1),
        (3, 60.0, "nothing", 0),
    ];
    for (step, (above, offset, key, count)) in steps.into_iter().enumerate() {
        let note = format!("step {step}");
        drop(frames.frame(clipped(above), &theme, &focus(key), &at(offset), &note));
        assert_eq!(rings(&frames), count, "{note}");
    }
    assert!(frames.spliced > 0, "no frame took rows out of the last tree");

    for (hidden, count) in [(false, 1), (true, 0), (false, 1)] {
        let mut root = clipped(1);
        let list = &mut root.children[0].children[1];
        if hidden {
            list.layout.display = Display::Hidden;
        }
        drop(frames.frame(root, &theme, &focus("list"), &at(0.0), "hidden"));
        assert_eq!(rings(&frames), count, "hidden: {hidden}");
    }
}

#[test]
fn a_ring_gained_out_of_sight_shows_when_its_box_comes_back_to_where_it_was() {
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    // A list that paints nothing of its own: only the ring tells whether it was painted again.
    let steps = [
        (0.0, "nothing", 0),
        (300.0, "nothing", 0),
        (300.0, "list", 0),
        (0.0, "list", 1),
    ];
    for (step, (offset, key, count)) in steps.into_iter().enumerate() {
        let scroll = BTreeMap::from([(NodeKey::new("page"), (0.0, offset))]);
        let note = format!("step {step}");
        drop(frames.frame(page(1, Overflow::Visible), &theme, &focus(key), &scroll, &note));
        let rings = drawn(&frames).iter().filter(|(_, part)| *part == Part::Focus).count();
        assert_eq!(rings, count, "{note}");
    }
}

#[test]
fn a_ring_round_a_mark_follows_the_mark() {
    let theme = Arc::new(Theme::dark());
    let mut frames = Frames::new();
    let control = |margin: f32, radius: &str| {
        let mut mark = row("mark");
        mark.layout.margin = Edges::all(margin);
        mark.style.radius = Some(radius.into());
        let mut control = boxed("control", (400.0, 200.0), Overflow::Visible).child(mark);
        control.style.effects.focus_ring = Some(FocusRing::Mark);
        Node::container("root").child(control)
    };
    for (step, (margin, radius)) in [
        (0.0, radius::SM),
        (12.0, radius::SM),
        (12.0, radius::LG),
        (3.0, radius::SM),
    ]
    .into_iter()
    .enumerate()
    {
        let note = format!("step {step}");
        drop(frames.frame(
            control(margin, radius),
            &theme,
            &focus("control"),
            &BTreeMap::new(),
            &note,
        ));
        position(&drawn(&frames), "control", Part::Focus);
    }
}
