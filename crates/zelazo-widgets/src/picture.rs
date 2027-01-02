use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, ImageSource, Justify, LayoutStyle, MediaFit, NineSlice, NodeKey, Overflow,
    Position, Size, Style,
};

/// A box that fills its parent and holds, centred, an inner box `{key}-picture` of the shape of a picture `size`
/// pixels large placed by `fit`: where a video or image node with that fit draws its picture. The children go into
/// the inner box, so a video in it with `MediaFit::Fill` draws exactly what `fit` would, and a line in fractions of
/// its box (`Polyline::in_box`) or a node placed in percent over it marks the same spot of the picture at any size or
/// zoom. `Cover` clips what sticks out. Until the first layout tells the box's size, or for a picture with no pixels,
/// the inner box fills the outer one.
pub fn picture_box<Msg: 'static>(
    cx: &ViewCx,
    key: &str,
    size: Option<(u32, u32)>,
    fit: MediaFit,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let share = cx
        .size(key)
        .zip(size)
        .filter(|(laid, (width, height))| laid.width > 0.0 && laid.height > 0.0 && *width > 0 && *height > 0)
        .map_or((1.0, 1.0), |(laid, picture)| {
            let [_, _, width, height] = fit.place([0.0, 0.0, laid.width, laid.height], picture);
            (width / laid.width, height / laid.height)
        });
    let percent = |share: f32| Dimension::Percent(100.0 * share);
    let picture = Element::container(NodeKey::joined(key, "-picture"))
        .layout(LayoutStyle {
            size: Size {
                width: percent(share.0),
                height: percent(share.1),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .with_children(children);
    let clip = if fit == MediaFit::Cover {
        Overflow::Clip
    } else {
        Overflow::Visible
    };
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            justify: Justify::Center,
            align_items: Align::Center,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            overflow_x: clip,
            overflow_y: clip,
            ..LayoutStyle::default()
        })
        .child(picture)
}

/// A column of `children` in a frame drawn by the picture `source`, cut along its borders by `slice`: the corners keep
/// their size at any size of the box, the rest is stretched. The children lie within the borders; a layout of its own
/// (`Element::layout`) may put them elsewhere. A button with such a frame is this with `on_press` and another `source`
/// for each of its states.
pub fn sliced_frame<Msg: 'static>(
    key: &str,
    source: impl Into<ImageSource>,
    slice: NineSlice,
    children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
    let [top, right, bottom, left] = slice.borders.map(|border| f32::from(border) * slice.scale.0);
    let edge = Some(0.0);
    let frame = Element::image(NodeKey::joined(key, "-frame"), source)
        .layout(LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: edge,
                right: edge,
                bottom: edge,
                left: edge,
            },
            ..LayoutStyle::default()
        })
        .style(Style::default().fit(MediaFit::Sliced(slice)));
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges {
                top,
                right,
                bottom,
                left,
            },
            ..LayoutStyle::default()
        })
        .child(frame)
        .with_children(children)
}
