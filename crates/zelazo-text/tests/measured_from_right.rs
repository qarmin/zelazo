//! Texts of a right-to-left area measured as they are painted: a full stop after "P" stands left of the word there,
//! without the kerning it has behind it.

use std::collections::BTreeMap;

use zelazo_ir::{Align, FlexDirection, Node, NodeKey, Size, TextPlacement, Token, TreeChanges, WritingDirection};
use zelazo_layout::{Layout, LayoutMemory, layout_window, layout_window_remembering};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::Theme;

const LABELS: [&str; 5] = [
    "Model P.",
    "see fig. T.",
    "one two F.\n12 V.",
    "abc \u{5d0}\u{5d1} 12 P.",
    "\"Way\" to Ty.",
];
const VIEWPORT: Size<f32> = Size {
    width: 900.0,
    height: 600.0,
};

fn page(direction: Option<WritingDirection>) -> Node {
    let labels = LABELS.iter().enumerate();
    let mut list = Node::container("list");
    list.layout.direction = FlexDirection::Column;
    list.layout.align_items = Align::Start;
    list.children = labels
        .map(|(at, text)| Node::text(format!("label-{at}"), *text))
        .collect();
    let mut root = Node::container("root");
    root.style.effects.direction = direction;
    root.children = vec![list];
    root
}

/// The labels that break or leave the box they were given once painted in it.
fn spoiled(layout: &Layout, text: &SharedText, theme: &Theme) -> Vec<&'static str> {
    let typography = theme.typography(&Token::from("type.body")).expect("the body type");
    let placement = TextPlacement {
        direction: Some(WritingDirection::Rtl),
        ..TextPlacement::default()
    };
    let spoiled = |&(at, label): &(usize, &'static str)| {
        let placed = layout
            .get(&NodeKey::new(format!("label-{at}")))
            .expect("a placed label");
        let room = (placed.rect.width, placed.rect.height, Some(placed.exact_width));
        let painted = text.with(|engine| engine.shape_placed(label, &typography, room, placement));
        painted.lines.len() != label.lines().count() || painted.width > placed.rect.width
    };
    let labels = LABELS.into_iter().enumerate();
    labels.filter(spoiled).map(|(_, label)| label).collect()
}

fn themes() -> [Theme; 2] {
    let pixel = "format = 1\nname = \"p\"\nextends = \"dark\"\ntext_advances = \"pixel\"\n";
    [Theme::dark(), zelazo_theme::load(pixel).expect("a valid theme").theme]
}

#[test]
fn a_label_in_an_area_from_the_right_gets_the_room_it_is_painted_in() {
    for theme in themes() {
        let text = SharedText::new();
        let measure = TextMeasure::new(text.clone(), theme.clone());
        let layout = layout_window(&page(Some(WritingDirection::Rtl)), VIEWPORT, &measure);
        assert_eq!(spoiled(&layout, &text, &theme), [""; 0], "{}", theme.name);
    }
}

#[test]
fn labels_are_measured_again_when_the_area_around_them_turns() {
    let text = SharedText::new();
    let measure = TextMeasure::new(text, Theme::dark());
    let mut memory = LayoutMemory::default();
    let directions = [None, Some(WritingDirection::Rtl), Some(WritingDirection::Ltr), None];
    for (frame, direction) in directions.into_iter().enumerate() {
        let root = page(direction);
        let mut changed = vec![false; LABELS.len() + 2];
        changed[0] = true;
        let changes = if frame == 0 {
            TreeChanges::All
        } else {
            TreeChanges::Nodes(changed)
        };
        let kept = layout_window_remembering(&root, VIEWPORT, &measure, &BTreeMap::new(), 0, &changes, &mut memory);
        let afresh = layout_window(&root, VIEWPORT, &measure);
        for (kept, afresh) in kept.nodes().iter().zip(afresh.nodes()) {
            assert_eq!(kept.rect, afresh.rect, "{:?} {direction:?}", kept.key);
        }
    }
}
