//! Fruit dragged from one basket to another: the baskets hear what is over them, a picture follows the pointer.

use zelazo_app::{DragOver, Element, Space, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, NodeKey, Size, tokens::color};
use zelazo_widgets::{BadgeKind, OptionSections, badge, column, drag_picture, group_box, muted, row_wrap};

use crate::{Msg, marks_page::MarkMsg};

pub(crate) const FRUIT: [&str; 4] = ["Apple", "Pear", "Plum", "Cherry"];
/// The same fruit, sorted into kinds.
pub(crate) fn fruit_by_kind() -> OptionSections {
    let (pomes, drupes) = FRUIT.split_at(2);
    OptionSections::new([("Pome fruit", pomes.to_vec()), ("Stone fruit", drupes.to_vec())])
}

const NAMES: [&str; 2] = ["Morning", "Evening"];
const WIDTH: f32 = 220.0;
const HEIGHT: f32 = 92.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BasketMsg {
    /// Something is over this basket, or over none.
    Over(Option<usize>),
    /// The fruit goes into the basket.
    Into { fruit: usize, basket: usize },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Baskets {
    /// The basket each fruit is in.
    pub places: [usize; FRUIT.len()],
    pub over: Option<usize>,
}

fn fruit_key(fruit: usize) -> NodeKey {
    NodeKey::indexed("fruit", fruit)
}

fn fruit_of(key: &NodeKey) -> Option<usize> {
    (0..FRUIT.len()).find(|&fruit| fruit_key(fruit) == *key)
}

fn told(basket: usize, drag: &DragOver) -> Option<Msg> {
    let msg = match drag {
        DragOver::Over(offered) => {
            fruit_of(&offered.from)?;
            BasketMsg::Over(Some(basket))
        }
        DragOver::Dropped(offered) => BasketMsg::Into {
            fruit: fruit_of(&offered.from)?,
            basket,
        },
        DragOver::Left => BasketMsg::Over(None),
    };
    Some(Msg::Mark(MarkMsg::Baskets(msg)))
}

impl Baskets {
    pub(crate) fn update(&mut self, msg: BasketMsg) {
        match msg {
            BasketMsg::Over(basket) => self.over = basket,
            BasketMsg::Into { fruit, basket } => {
                self.over = None;
                if let Some(place) = self.places.get_mut(fruit) {
                    *place = basket;
                }
            }
        }
    }

    pub(crate) fn view(self, cx: &ViewCx) -> Element<Msg> {
        let baskets = NAMES.iter().enumerate().map(|(basket, name)| {
            let inside = FRUIT
                .iter()
                .zip(self.places)
                .enumerate()
                .filter(|(_, (_, place))| *place == basket)
                .map(|(fruit, (name, _))| {
                    badge(cx, fruit_key(fruit).as_str(), *name, BadgeKind::Info)
                        .carries()
                        .keeps_focus()
                });
            let key = NodeKey::indexed("basket", basket);
            let border = if self.over == Some(basket) {
                color::ACCENT
            } else {
                color::BORDER
            };
            Element::container(key.clone())
                .layout(LayoutStyle {
                    direction: FlexDirection::Column,
                    gap: cx.space(Space::Sm),
                    padding: Edges::all(cx.space(Space::Sm)),
                    size: Size {
                        width: Dimension::Px(WIDTH),
                        height: Dimension::Auto,
                    },
                    min_size: Size {
                        width: Dimension::Auto,
                        height: Dimension::Px(HEIGHT),
                    },
                    ..LayoutStyle::default()
                })
                .style_with(|mut style| {
                    style.border = Some(border.into());
                    style
                })
                .on_drag_over(move |drag| told(basket, drag))
                .child(muted(NodeKey::joined(key.as_str(), "-name").as_str(), *name))
                .child(row_wrap(
                    cx,
                    NodeKey::joined(key.as_str(), "-fruit").as_str(),
                    Space::Sm,
                    inside,
                ))
        });
        let baskets = row_wrap(cx, "baskets-row", Space::Md, baskets);
        let hint = muted(
            "baskets-hint",
            "Drag a fruit to the other basket; Escape leaves it where it is",
        );
        group_box(
            cx,
            "baskets",
            "Things carried from one place to another",
            [column(cx, "baskets-column", Space::Sm, [hint, baskets])],
        )
    }

    /// The fruit beside the pointer.
    pub(crate) fn picture(cx: &ViewCx) -> Option<Element<Msg>> {
        drag_picture(cx, "carried", |carried| {
            let name = FRUIT.get(fruit_of(&carried.from)?)?;
            Some(badge(cx, "carried-fruit", *name, BadgeKind::Info))
        })
    }
}
