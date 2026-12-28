//! Where the user is in a process of a few steps, such as an import or a first run.

use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Cursor, Dimension, EventKind, Justify, LayoutStyle, NodeKey, Polyline, Position, Role, Size, State, Style,
    tokens::{color, radius, typography},
};

use crate::{
    first_that_fits::fits,
    style::{boxed, colored, px, token, veiled},
};

const DISC: f32 = 24.0;
const CHECK: [[f32; 2]; 3] = [[7.0, 12.5], [10.5, 16.0], [17.0, 8.5]];
const CHECK_WIDTH: f32 = 2.0;
const LINE_HEIGHT: f32 = 2.0;
const LINE_LEAST: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Done,
    Here,
    Ahead,
}

/// The `steps` of a process side by side, a line between them that is filled as far as the user came: the ones before
/// `current` have a check and pressing step `i` of them goes back with `map(i)`; the rest cannot be pressed. A
/// `current` past the last step shows the whole process as done. A row too narrow for
/// every name shows only that of the current step, which ends in an ellipsis when even that has no room.
pub fn stepper<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: impl Into<String>,
    steps: impl IntoIterator<Item = impl Into<String>>,
    current: usize,
    map: impl Fn(usize) -> Msg + Send + Sync + 'static,
) -> Element<Msg> {
    let steps: Vec<String> = steps.into_iter().map(Into::into).collect();
    let name = name.into();
    let map: Goes<Msg> = Arc::new(map);
    let named = row(cx, key, name.clone(), &steps, current, (true, &map));
    if fits(cx, key, &named) {
        named
    } else {
        row(cx, key, name, &steps, current, (false, &map))
    }
}

type Goes<Msg> = Arc<dyn Fn(usize) -> Msg + Send + Sync>;

fn row<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    name: String,
    steps: &[String],
    current: usize,
    (all_named, map): (bool, &Goes<Msg>),
) -> Element<Msg> {
    let count = steps.len();
    let mut children = Vec::with_capacity(count * 2);
    for (index, title) in steps.iter().enumerate() {
        if index > 0 {
            children.push(line(key, index, index <= current));
        }
        let progress = match index.cmp(&current) {
            std::cmp::Ordering::Less => Progress::Done,
            std::cmp::Ordering::Equal => Progress::Here,
            std::cmp::Ordering::Greater => Progress::Ahead,
        };
        let named = all_named || progress == Progress::Here;
        let step = step(cx, key, index, (title.clone(), named), progress)
            .map_node(|node| node.described(format!("{} / {count}", index + 1)));
        let map = Arc::clone(map);
        children.push(if progress == Progress::Done {
            step.cursor(Cursor::Pointer)
                .on_event(Handler::Map(Arc::new(move |_| Some(map(index)))), EventKind::Press)
        } else {
            step
        });
    }
    Element::new(key, Role::Group)
        .named(name)
        .layout(LayoutStyle {
            direction: cx.row_direction(),
            align_items: Align::Center,
            // As wide as its place, not as its content: how much room the names have is read from it.
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            gap: cx.space(Space::Sm),
            ..LayoutStyle::default()
        })
        .with_children(children)
}

fn line<Msg>(key: &str, index: usize, passed: bool) -> Element<Msg> {
    let mut layout = LayoutStyle {
        size: px(LINE_LEAST, LINE_HEIGHT),
        grow: 1.0,
        shrink: 0.0,
        ..LayoutStyle::default()
    };
    layout.min_size.width = Dimension::Px(LINE_LEAST);
    Element::container(NodeKey::formatted(format_args!("{key}-line-{index}")))
        .layout(layout)
        .style(boxed(
            if passed { color::ACCENT } else { color::BORDER },
            None,
            radius::FULL,
        ))
}

fn step<Msg>(cx: &ViewCx, key: &str, index: usize, (title, named): (String, bool), progress: Progress) -> Element<Msg> {
    let key = NodeKey::formatted(format_args!("{key}-{index}"));
    let mut style = veiled(cx);
    if progress != Progress::Done {
        style.fill = None;
    }
    style.foreground = Some(token(if progress == Progress::Here {
        color::ON_SURFACE
    } else {
        color::ON_SURFACE_MUTED
    }));
    let mut layout = LayoutStyle {
        direction: cx.row_direction(),
        align_items: Align::Center,
        gap: cx.space(Space::Sm),
        ..LayoutStyle::default()
    };
    layout.min_size.width = Dimension::Px(cx.beside_text(DISC));
    layout.min_size.height = Dimension::Px(cx.controls().height);
    Element::new(
        key.clone(),
        if progress == Progress::Done {
            Role::Link
        } else {
            Role::Label
        },
    )
    .named(title.clone())
    .state(State {
        selected: progress == Progress::Here,
        ..State::default()
    })
    .layout(layout)
    .style(style)
    .child(disc(&key, index, progress, cx.beside_text(DISC)))
    .with_children(named.then(|| Element::text(NodeKey::joined(key.as_str(), "-label"), title).ellipsis()))
}

/// The number of a step in a circle, or a check once it is done.
fn disc<Msg>(key: &NodeKey, index: usize, progress: Progress, side: f32) -> Element<Msg> {
    let mut style = match progress {
        Progress::Done => boxed(color::ACCENT, None, radius::FULL),
        Progress::Here => boxed(color::SURFACE, Some(color::ACCENT), radius::FULL),
        Progress::Ahead => boxed(color::SURFACE, Some(color::BORDER), radius::FULL),
    };
    style.foreground = Some(token(match progress {
        Progress::Done => color::ON_ACCENT,
        Progress::Here => color::ON_SURFACE,
        Progress::Ahead => color::ON_SURFACE_MUTED,
    }));
    let mark = if progress == Progress::Done {
        check(key, side)
    } else {
        Element::text(NodeKey::joined(key.as_str(), "-number"), (index + 1).to_string()).style(Style {
            typography: Some(token(typography::CAPTION)),
            ..Style::default()
        })
    };
    Element::container(NodeKey::joined(key.as_str(), "-disc"))
        .layout(LayoutStyle {
            size: px(side, side),
            justify: Justify::Center,
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(style)
        .child(mark)
}

fn check<Msg>(key: &NodeKey, side: f32) -> Element<Msg> {
    let mut layout = LayoutStyle {
        position: Position::Absolute,
        size: px(side, side),
        ..LayoutStyle::default()
    };
    (layout.inset.left, layout.inset.top) = (Some(0.0), Some(0.0));
    Element::line(
        NodeKey::joined(key.as_str(), "-check"),
        Polyline::new(
            CHECK.map(|point| point.map(|at| at * side / DISC)).to_vec(),
            CHECK_WIDTH,
        ),
    )
    .layout(layout)
    .style(colored(None, Some(color::ON_ACCENT)))
}
