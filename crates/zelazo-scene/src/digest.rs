//! A hash of everything painting reads from a node itself: equal digests mean the node paints what it painted.

use zelazo_ir::{Digest, Node, Primitive, TextContent};

/// Everything `Painter::paint` reads from the node itself; its key, its place and what it inherits are compared apart.
pub(crate) fn digest_of(node: &Node) -> u64 {
    let mut bytes = Digest::default();
    let style = &node.style;
    bytes.token(style.fill.as_ref());
    bytes.token(style.foreground.as_ref());
    bytes.token(style.border.as_ref());
    bytes.token(style.radius.as_ref());
    bytes.token(style.typography.as_ref());
    let effects = &*style.effects;
    bytes.token(effects.variant.as_ref());
    bytes.token(effects.elevation.as_ref());
    bytes.token(effects.motion.as_ref());
    bytes.tag(effects.opacity.map_or(255, |percent| percent.min(254)));
    bytes.tag(effects.corners.as_ref().map_or(u8::MAX, zelazo_ir::Corners::bits));
    for corner in effects.corners.iter().flat_map(zelazo_ir::Corners::each) {
        if let Some(token) = corner.token() {
            bytes.token(Some(token));
        }
    }
    bytes.word(effects.text.map_or(u64::MAX, |placement| u64::from(placement.bits())));
    bytes.tag(u8::from(effects.border_width.is_some()));
    bytes.float(effects.border_width.map_or(0.0, |width| width.0));
    bytes.tag(u8::from(effects.border_dash.is_some()));
    for length in effects.border_dash.into_iter().flatten() {
        bytes.float(length.0);
    }
    bytes.tag(u8::from(effects.border_open.is_some()));
    for word in effects.border_open.iter().flat_map(|opening| opening.words()) {
        bytes.word(u64::from(word));
    }
    for transform in [effects.transform, effects.enter] {
        bytes.tag(u8::from(transform.is_some()));
        let angle = |t: &zelazo_ir::Transform| t.angle.map_or(f32::NAN, |angle| angle.0);
        for value in transform.iter().flat_map(|t| [t.x.0, t.y.0, t.scale.0, angle(t)]) {
            bytes.float(value);
        }
    }
    bytes.tag(u8::from(effects.text_shift.is_some()));
    bytes.float(effects.text_shift.map_or(0.0, |shift| shift.0));
    for span in &effects.text_spans {
        bytes.number(span.start);
        bytes.number(span.end);
        for token in [&span.color, &span.typography, &span.fill] {
            bytes.token(token.as_ref());
        }
        bytes.tag(span.lines());
    }
    bytes.word(effects.text_decoration.bits());
    bytes.tag(u8::from(node.state.disabled));
    bytes.tag(u8::from(node.state.selected));
    bytes.tag(u8::from(node.listens.interactive()) | u8::from(node.listens.highlights()) << 1);
    bytes.tag(node.role as u8);
    bytes.tag(node.layer as u8);
    bytes.text(node.forward_focus().map_or("", zelazo_ir::NodeKey::as_str));
    bytes.tag(effects.shown.map_or(u8::MAX, zelazo_ir::Shown::bits));
    bytes.tag(u8::from(effects.part));
    bytes.tag(u8::from(effects.steady) | u8::from(effects.lit_whole) << 1);
    bytes.tag(effects.focus_ring.map_or(u8::MAX, zelazo_ir::FocusRing::bits));
    bytes.tag(u8::from(effects.fit.is_some()));
    for word in effects.fit.into_iter().flat_map(zelazo_ir::MediaFit::bits) {
        bytes.word(word);
    }
    bytes.tag(effects.sampling.map_or(u8::MAX, zelazo_ir::Sampling::bits));
    bytes.tag(u8::from(effects.backdrop_blur.is_some()));
    bytes.float(effects.backdrop_blur.map_or(0.0, |blur| blur.0));
    bytes.tag(u8::from(effects.theme.is_some()) | effects.travel.bits() << 1);
    bytes.tag(effects.direction.map_or(u8::MAX, |direction| direction as u8));
    // Clipping makes a node with a radius cut its children along its corners.
    bytes.tag(node.layout.overflow_x as u8 | (node.layout.overflow_y as u8) << 2);
    bytes.text(effects.theme.as_deref().unwrap_or_default());
    let padding = node.layout.padding;
    for side in [padding.top, padding.right, padding.bottom, padding.left] {
        bytes.float(side);
    }
    match &node.kind {
        Primitive::Container => bytes.tag(0),
        Primitive::Text(TextContent::Literal(text)) => {
            bytes.tag(1);
            bytes.text(text);
        }
        Primitive::Text(TextContent::Message(id)) => {
            bytes.tag(2);
            bytes.text(id);
        }
        Primitive::Image(source) => {
            bytes.tag(3);
            bytes.tag(u8::from(source.is_mask()));
            bytes.text(source.name());
        }
        Primitive::Video(source) => {
            bytes.tag(4);
            bytes.text(source);
        }
        Primitive::Canvas(source) => {
            bytes.tag(5);
            bytes.text(source);
        }
        Primitive::Polyline(line) => {
            bytes.tag(6);
            bytes.float(line.width);
            bytes.tag(u8::from(line.closed));
            bytes.tag(line.cap as u8);
            bytes.tag(line.points_in as u8);
            bytes.tag(u8::from(line.dash.is_some()));
            for length in line.dash.iter().flatten() {
                bytes.float(*length);
            }
            bytes.tag(u8::from(line.spin.is_some()));
            if let Some(spin) = line.spin {
                bytes.number(spin.turn_ms.get());
                bytes.number(u32::from(spin.steps.get()));
            }
            bytes.number(line.breaks.len() as u32);
            for at in &line.breaks {
                bytes.number(*at);
            }
            for [x, y] in &line.points {
                bytes.float(*x);
                bytes.float(*y);
            }
        }
        Primitive::Gradient(gradient) => {
            bytes.tag(7);
            bytes.float(gradient.angle_degrees());
            bytes.tag(gradient.shape as u8);
            for stop in std::iter::once(&gradient.from)
                .chain(&gradient.via)
                .chain([&gradient.to])
            {
                bytes.text(stop.as_str());
            }
        }
        _ => bytes.tag(8),
    }
    bytes.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_longer_than_the_buffer_still_tells_its_texts_apart() {
        let long = |tail: &str| Node::text("t", format!("{}{tail}", "x".repeat(600)));
        assert_eq!(digest_of(&long("a")), digest_of(&long("a")));
        assert_ne!(digest_of(&long("a")), digest_of(&long("b")));
        let filled = |fill: &str| {
            long("a").style(zelazo_ir::Style {
                fill: Some(zelazo_ir::Token::new(fill.to_owned())),
                ..zelazo_ir::Style::default()
            })
        };
        assert_ne!(digest_of(&filled("color.a")), digest_of(&filled("color.b")));
        let line = |last: f32| Node::polyline("l", (0..200).map(|x| [x as f32, last]).collect(), 1.0);
        assert_ne!(digest_of(&line(1.0)), digest_of(&line(2.0)));
        assert_ne!(digest_of(&Node::text("t", "ab")), digest_of(&Node::container("t")));
        let text = || Node::text("t", "abc");
        let spanned =
            |end: usize, color: &'static str| text().style(zelazo_ir::Style::default().text_color(0..end, color));
        assert_ne!(digest_of(&text()), digest_of(&spanned(1, "color.a")));
        assert_ne!(digest_of(&spanned(1, "color.a")), digest_of(&spanned(2, "color.a")));
        assert_ne!(digest_of(&spanned(1, "color.a")), digest_of(&spanned(1, "color.b")));
        let shifted = text().style(zelazo_ir::Style::default().text_shift(1.0));
        assert_ne!(digest_of(&text()), digest_of(&shifted));
        let looks = [
            zelazo_ir::Style::default(),
            zelazo_ir::Style::default().shown_as(zelazo_ir::Shown::Hovered),
            zelazo_ir::Style::default().shown_as(zelazo_ir::Shown::Pressed),
            zelazo_ir::Style::default().shown_as(zelazo_ir::Shown::Focused),
            zelazo_ir::Style::default().part(),
            zelazo_ir::Style::default().focus_ring(zelazo_ir::FocusRing::Hidden),
            zelazo_ir::Style::default().text_decoration(zelazo_ir::TextDecoration::UNDERLINE),
            zelazo_ir::Style::default().text_decoration(zelazo_ir::TextDecoration::LINE_THROUGH),
            zelazo_ir::Style::default().text_decoration(zelazo_ir::TextDecoration::under_character(0)),
            zelazo_ir::Style::default().text_decoration(zelazo_ir::TextDecoration::under_character(1)),
            zelazo_ir::Style::default().border_dash(3.0, 3.0),
        ]
        .map(|style| digest_of(&text().style(style)));
        for (index, look) in looks.iter().enumerate() {
            assert!(
                !looks[..index].contains(look),
                "look {index} paints like an earlier one"
            );
        }
    }
}
