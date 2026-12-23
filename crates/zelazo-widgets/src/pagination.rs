//! The numbers of the pages of a long result, with gaps where there are too many of them.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{Align, Dimension, EventKind, LayoutStyle, NodeKey, Role, State, WritingDirection};

use crate::{
    button::{Button, ButtonKind, button},
    icons::{Glyph, glyph},
    text::muted,
};

const CHEVRON: f32 = 14.0;
/// Numbers and gaps shown at most: always as many once there are more pages, so nothing moves under the pointer.
const PLACES: usize = 7;
/// The pages in a row at an end of the numbers, before the gap.
const AT_END: usize = PLACES - 2;

/// The words of a [`pagination`] a screen reader says, for a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaginationLabels {
    pub previous: String,
    pub next: String,
}

impl Default for PaginationLabels {
    fn default() -> Self {
        Self {
            previous: "Previous page".to_owned(),
            next: "Next page".to_owned(),
        }
    }
}

/// A place in the row: a page, or a gap that stands for the pages between its neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Page(usize),
    Gap,
}

/// The first page, the last one and those around `current`.
fn places(count: usize, current: usize) -> Vec<Place> {
    let pages = |range: std::ops::Range<usize>| range.map(Place::Page);
    if count <= PLACES {
        return pages(0..count).collect();
    }
    let last = [Place::Page(count - 1)];
    let first = [Place::Page(0)];
    if current + 1 < AT_END {
        pages(0..AT_END).chain([Place::Gap]).chain(last).collect()
    } else if count - current < AT_END {
        first
            .into_iter()
            .chain([Place::Gap])
            .chain(pages(count - AT_END..count))
            .collect()
    } else {
        let middle = pages(current - 1..current + 2);
        first
            .into_iter()
            .chain([Place::Gap])
            .chain(middle)
            .chain([Place::Gap])
            .chain(last)
            .collect()
    }
}

/// Buttons for `count` pages, of which `current` (from 0) is shown: the first, the last and the ones around it, and
/// one page back and on. Pressing page `i` sends `on_page(i)`. The keys are `<key>-page-<i>`, `<key>-previous` and
/// `<key>-next`.
pub fn pagination<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    (count, current): (usize, usize),
    on_page: impl Fn(usize) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    pagination_labeled(cx, key, name, (count, current), on_page, &PaginationLabels::default())
}

pub fn pagination_labeled<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    (count, current): (usize, usize),
    on_page: impl Fn(usize) -> Msg + Send + Sync + 'static,
    labels: &PaginationLabels,
) -> Element<Msg> {
    let on_page = Arc::new(on_page);
    let goes_to = |element: Element<Msg>, page: usize| {
        let on_page = Arc::clone(&on_page);
        element.on_event(Handler::Map(Arc::new(move |_| Some(on_page(page)))), EventKind::Press)
    };
    let current = current.min(count.saturating_sub(1));
    let (back, on) = match cx.direction() {
        WritingDirection::Ltr => (Glyph::ChevronLeft, Glyph::ChevronRight),
        WritingDirection::Rtl => (Glyph::ChevronRight, Glyph::ChevronLeft),
    };
    let step = |part: &str, label: &str, which: Glyph, page: Option<usize>| {
        let step = NodeKey::joined(key, part);
        let icon = glyph(NodeKey::joined(step.as_str(), "-glyph").as_str(), which, CHEVRON);
        let step = button(cx, step, label).ghost().disabled(page.is_none()).icon_only(icon);
        match page {
            Some(page) => goes_to(step, page),
            None => step,
        }
    };
    let previous = step("-previous", &labels.previous, back, current.checked_sub(1));
    let next = step(
        "-next",
        &labels.next,
        on,
        Some(current + 1).filter(|&page| page < count),
    );
    let numbers = places(count, current)
        .into_iter()
        .enumerate()
        .map(|(place, shown)| match shown {
            Place::Page(page) => goes_to(number(cx, key, page, page == current), page),
            Place::Gap => gap(cx, key, place),
        });
    Element::new(key, Role::Group)
        .named(name.into())
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            wrap: true,
            align_items: Align::Center,
            gap: cx.space(Space::Xs),
            ..LayoutStyle::default()
        })
        .child(previous)
        .with_children(numbers)
        .child(next)
}

fn number<Msg>(cx: &ViewCx, key: &str, page: usize, here: bool) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{key}-page-{page}"));
    let kind = if here { ButtonKind::Primary } else { ButtonKind::Ghost };
    let number: Button<'_> = button(cx, key, (page + 1).to_string()).kind(kind);
    let least = cx.controls().height;
    number.build().map_node(|mut node| {
        node.layout.min_size.width = Dimension::Px(least);
        node.state = State {
            selected: here,
            ..node.state
        };
        node
    })
}

fn gap<Msg>(cx: &ViewCx, key: &str, place: usize) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{key}-gap-{place}"));
    let side = cx.controls().height;
    Element::container(key.clone())
        .layout(LayoutStyle {
            size: crate::style::px(side, side),
            justify: zelazo_ir::Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(muted(NodeKey::joined(key.as_str(), "-dots").as_str(), "..."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(count: usize, current: usize) -> String {
        let places = places(count, current).into_iter().map(|place| match place {
            Place::Page(page) => (page + 1).to_string(),
            Place::Gap => "-".to_owned(),
        });
        places.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_long_row_keeps_its_length_and_both_ends() {
        assert_eq!(shown(0, 0), "");
        assert_eq!(shown(1, 0), "1");
        assert_eq!(shown(7, 3), "1 2 3 4 5 6 7");
        assert_eq!(shown(8, 0), "1 2 3 4 5 - 8");
        assert_eq!(shown(20, 3), "1 2 3 4 5 - 20");
        assert_eq!(shown(20, 4), "1 - 4 5 6 - 20");
        assert_eq!(shown(20, 15), "1 - 15 16 17 - 20");
        assert_eq!(shown(20, 16), "1 - 16 17 18 19 20");
        for count in 8..30 {
            for current in 0..count {
                let row = places(count, current);
                assert_eq!(row.len(), PLACES);
                assert!(row.contains(&Place::Page(current)));
                let pages: Vec<usize> = row
                    .iter()
                    .filter_map(|place| match place {
                        Place::Page(page) => Some(*page),
                        Place::Gap => None,
                    })
                    .collect();
                assert!(pages.is_sorted() && pages[0] == 0 && pages.last() == Some(&(count - 1)));
            }
        }
    }
}
