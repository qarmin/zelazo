//! Where the user is in a hierarchy, each step up a link: the folders of a path, the pages above a page of settings.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, Edges, EventKind, LayoutStyle, NodeKey, Role, State, WritingDirection,
    tokens::{color, radius},
};

use crate::{
    icons::{Glyph, glyph},
    style::{boxed, token},
};

const CHEVRON: f32 = 12.0;

/// The `parts` from the top of the hierarchy down, a chevron between them; pressing part `i` sends `map(i)`. The last
/// one is where the user is and cannot be pressed. In a narrow row the parts end in an ellipsis.
pub fn breadcrumb<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    parts: impl IntoIterator<Item = impl Into<String>>,
    map: impl Fn(usize) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let parts: Vec<String> = parts.into_iter().map(Into::into).collect();
    let map = Arc::new(map);
    let last = parts.len().saturating_sub(1);
    let onward = match cx.direction() {
        WritingDirection::Ltr => Glyph::ChevronRight,
        WritingDirection::Rtl => Glyph::ChevronLeft,
    };
    let mut children = Vec::with_capacity(parts.len() * 2);
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            children.push(glyph(&format!("{key}-chevron-{index}"), onward, CHEVRON));
        }
        let crumb = crumb(cx, key, index, part, index == last);
        let map = Arc::clone(&map);
        children.push(if index == last {
            crumb
        } else {
            crumb
                .cursor(Cursor::Pointer)
                .on_event(Handler::Map(Arc::new(move |_| Some(map(index)))), EventKind::Press)
        });
    }
    Element::new(key, Role::Group)
        .named(name.into())
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .with_children(children)
}

fn crumb<Msg>(cx: &ViewCx, key: &str, index: usize, part: String, here: bool) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{key}-{index}"));
    let mut style = boxed(color::GHOST, None, radius::SM);
    if here {
        style.fill = None;
    }
    style.foreground = Some(token(if here {
        color::ON_SURFACE
    } else {
        color::ON_SURFACE_MUTED
    }));
    let mut layout = LayoutStyle {
        padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
        align_items: Align::Center,
        ..LayoutStyle::default()
    };
    layout.min_size.width = Dimension::Px(0.0);
    layout.min_size.height = Dimension::Px(cx.controls().height);
    Element::new(key.clone(), if here { Role::Label } else { Role::Link })
        .named(part.clone())
        .state(State {
            selected: here,
            ..State::default()
        })
        .layout(layout)
        .style(style)
        .child(Element::text(NodeKey::joined(key.as_str(), "-label"), part).ellipsis())
}
