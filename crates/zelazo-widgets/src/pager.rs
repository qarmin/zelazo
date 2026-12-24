use std::sync::Arc;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, FlexDirection, Justify, LayoutStyle, NodeKey, Overflow, RevealFocus, Role, WritingDirection,
    tokens::{color, radius},
};

use crate::style::{boxed, px};

const DOT: f32 = 8.0;
/// Pages this far from the one shown are built; the others stand as empty boxes of their size.
const NEAR: usize = 1;

/// Screens side by side that a drag or a turn of the wheel turns one at a time (Qt `SwipeView`, Android `ViewPager`),
/// with a row of dots under them that marks the page shown. The keyboard focus takes its page into view, so Tab goes on
/// from the last control of a page to the first of the next. A page is as wide as the pager and as high as its content.
/// Only the page shown and its neighbours are built. The pager keeps no state: it reads where its box is scrolled, tells
/// the application the page it shows (`on_page`) and turns to a page the application asks for (`show`).
pub struct Pager<'a, Msg> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    count: usize,
    size: (f32, f32),
    show: Option<(usize, u64)>,
    on_page: Option<Arc<dyn Fn(usize) -> Msg + Send + Sync>>,
}

pub fn pager<Msg>(
    cx: &ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    count: usize,
    size: (f32, f32),
) -> Pager<'_, Msg> {
    Pager {
        cx,
        key: key.into(),
        name: name.into(),
        count,
        size,
        show: None,
        on_page: None,
    }
}

/// The key of the box that scrolls the pages of the pager `key`.
pub fn pager_pages_key(key: &str) -> NodeKey {
    NodeKey::joined(key, "-pages")
}

impl<Msg: 'static> Pager<'_, Msg> {
    /// Turns to `page` whenever `request` changes (see `Element::scroll_to`); a drag turns pages again after it.
    #[must_use]
    pub fn show(mut self, page: usize, request: u64) -> Self {
        self.show = Some((page, request));
        self
    }

    /// Hears the page most of the box shows after every move of a drag, of the wheel and of the glide after them, so the
    /// same page may come several times; a page turned to by `show` is not told back.
    #[must_use]
    pub fn on_page(mut self, map: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Self {
        self.on_page = Some(Arc::new(map));
        self
    }

    /// Which place from the left the page `index` has, and which page has the place `index`.
    fn turned(&self) -> impl Fn(usize) -> usize + Send + Sync + use<Msg> {
        let (direction, last) = (self.cx.direction(), self.count.saturating_sub(1));
        move |index| match direction {
            WritingDirection::Ltr => index.min(last),
            WritingDirection::Rtl => last - index.min(last),
        }
    }

    /// The page the pager shows now: the one most of the box sees.
    pub fn current(&self) -> usize {
        let width = f64::from(self.size.0.max(1.0));
        let at = (self.cx.scroll(pager_pages_key(&self.key).as_str()).x / width).round();
        self.turned()(at.max(0.0) as usize)
    }

    /// `page(index)` builds the page at `index`.
    pub fn build(self, page: impl Fn(usize) -> Element<Msg>) -> Element<Msg> {
        let (width, height) = self.size;
        let current = self.current();
        let near = current.saturating_sub(NEAR)..=current.saturating_add(NEAR);
        let pages_key = pager_pages_key(&self.key);
        let turned = self.turned();
        let pages = (0..self.count).map(|index| {
            let slot = Element::new(
                NodeKey::formatted(format_args!("{}-page-{index}", self.key)),
                Role::Group,
            )
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: px(width, height),
                shrink: 0.0,
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            });
            if near.contains(&index) {
                slot.child(page(index))
            } else {
                slot
            }
        });
        let mut strip = Element::new(pages_key, Role::ScrollView)
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                size: px(width, height),
                overflow_x: Overflow::ScrollHidden,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(pages)
            .drag_pages(width)
            .reveals_focus(RevealFocus::Nearest);
        if let Some((page, request)) = self.show {
            strip = strip.scroll_to_point(request, turned(page) as f64 * f64::from(width), 0.0);
        }
        if let Some(map) = self.on_page {
            let page_width = f64::from(width.max(1.0));
            strip = strip.on_scroll(move |x, _| map(turned((x / page_width).round().max(0.0) as usize)));
        }
        let dots = (0..self.count).map(|index| {
            let fill = if index == current { color::ACCENT } else { color::BORDER };
            Element::container(NodeKey::formatted(format_args!("{}-dot-{index}", self.key)))
                .layout(LayoutStyle {
                    size: px(DOT, DOT),
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(boxed(fill, None, radius::FULL))
        });
        let indicator = Element::new(NodeKey::joined(&self.key, "-dots"), Role::Group)
            .named(format!("Page {} of {}", current + 1, self.count))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: self.cx.space(Space::Sm),
                justify: Justify::Center,
                align_items: Align::Center,
                size: px(width, DOT),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children(dots);
        Element::new(self.key, Role::Group)
            .named(self.name)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Sm),
                size: zelazo_ir::Size {
                    width: Dimension::Px(width),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(strip)
            .child(indicator)
    }
}
