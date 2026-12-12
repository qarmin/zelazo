//! A hash of a node's own content: equal digests of the same place in two trees mean the node is what it was, which
//! is how a frame finds the nodes it has to look at again.

use crate::layout::{Dimension, LayoutStyle, Track};
use crate::layout_repr::Grid;
use crate::node::{Node, Primitive, TextContent};
use crate::state::{State, Value};
use crate::style::{FocusRing, MediaFit, Shown, Style, Token, Transform};
use crate::style_repr::Effects;

/// A 64-bit hash fed a word at a time: each word is mixed in by a multiplication to 128 bits whose halves are
/// folded together (as in wyhash and foldhash), which costs a few instructions where gathering bytes for a block
/// hash costs a call per field, and every node of a view is hashed in every frame.
pub struct Digest {
    state: u64,
}

const SEED: u64 = 0x243F_6A88_85A3_08D3;
const MULTIPLE: u64 = 6_364_136_223_846_793_005;
const PAD: u64 = 0x1319_8A2E_0370_7344;
// A NaN payload in both halves, so no pair of real lengths turns the multiplier to zero.
const PAIR: u64 = 0x7FC4_A409_FFB2_2938;

#[inline(always)]
const fn mix(a: u64, b: u64) -> u64 {
    let product = (a as u128).wrapping_mul(b as u128);
    (product as u64) ^ ((product >> 64) as u64)
}

impl Default for Digest {
    fn default() -> Self {
        Self { state: SEED }
    }
}

impl Digest {
    #[inline(always)]
    pub fn word(&mut self, word: u64) {
        self.state = mix(self.state ^ word, MULTIPLE);
    }

    #[inline]
    pub fn tag(&mut self, tag: u8) {
        self.word(u64::from(tag));
    }

    /// The bits as they are: a negative zero is not a zero and a NaN is itself.
    #[inline]
    pub fn float(&mut self, value: f32) {
        self.word(u64::from(value.to_bits()));
    }

    #[inline]
    pub fn number(&mut self, value: u32) {
        self.word(u64::from(value));
    }

    /// Two floats in one word.
    #[inline]
    fn floats(&mut self, first: f32, second: f32) {
        self.word(u64::from(first.to_bits()) << 32 | u64::from(second.to_bits()));
    }

    /// Up to eight small values in one word.
    #[inline]
    fn tags<const N: usize>(&mut self, tags: [u8; N]) {
        let mut bytes = [0_u8; 8];
        for (byte, tag) in bytes.iter_mut().zip(tags) {
            *byte = tag;
        }
        self.word(u64::from_le_bytes(bytes));
    }

    #[inline]
    pub fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    /// With their count, so two runs in a row cannot be read as two others.
    #[inline]
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.word(bytes.len() as u64);
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.word(u64::from_le_bytes(*chunk));
        }
        // Up to seven bytes in one word without copying them out one by one: two overlapping halves, or the first,
        // middle and last byte, which with the count known are all of them.
        let last = match (rest.first_chunk::<4>(), rest.last_chunk::<4>()) {
            (Some(low), Some(high)) => {
                Some(u64::from(u32::from_le_bytes(*low)) | u64::from(u32::from_le_bytes(*high)) << 32)
            }
            _ => rest.first().map(|first| {
                let byte = |at: usize| u64::from(rest.get(at).copied().unwrap_or(0));
                u64::from(*first) | byte(rest.len() / 2) << 8 | byte(rest.len() - 1) << 16
            }),
        };
        if let Some(last) = last {
            self.word(last);
        }
    }

    /// A token whose name is borrowed for the whole program is fed as the place of that name, one word where its bytes
    /// take three or four; the same name built into a `String` hashes apart from it, which only costs a frame work.
    #[inline]
    pub fn token(&mut self, token: Option<&Token>) {
        const MARK: u64 = 1 << 63;
        match token {
            Some(token) => match token.as_static() {
                Some(name) if (name.as_ptr().addr() as u64) < 1 << 47 && name.len() < 0xffff => {
                    self.word(MARK | (name.as_ptr().addr() as u64) << 16 | name.len() as u64);
                }
                _ => self.text(token.as_str()),
            },
            // No text is this long, and no address this far.
            None => self.word(u64::MAX),
        }
    }

    /// Two words for one multiplication, the second one as the multiplier: half the chain of feeding them one by one.
    #[inline(always)]
    fn pair(&mut self, first: u64, second: u64) {
        self.state = mix(self.state ^ first, second ^ PAIR);
    }

    pub fn finish(&self) -> u64 {
        mix(self.state, PAD).rotate_left((self.state & 63) as u32)
    }

    fn tracks(&mut self, tracks: &[Track]) {
        self.word(tracks.len() as u64);
        for track in tracks {
            let (tag, value) = match *track {
                Track::Px(value) => (0, value),
                Track::Percent(value) => (1, value),
                Track::Fr(value) => (2, value),
                Track::Auto => (3, 0.0),
                Track::MinContent => (4, 0.0),
                Track::MaxContent => (5, 0.0),
            };
            self.word(tag << 32 | u64::from(value.to_bits()));
        }
    }

    fn layout(&mut self, layout: &LayoutStyle) {
        let LayoutStyle {
            display,
            direction,
            wrap,
            gap,
            padding,
            margin,
            size,
            min_size,
            max_size,
            grow,
            shrink,
            basis,
            align_items,
            align_self,
            justify,
            position,
            inset,
            overflow_x,
            overflow_y,
            aspect_ratio,
            grid,
        } = layout;
        let floats = |first: f32, second: f32| u64::from(first.to_bits()) << 32 | u64::from(second.to_bits());
        let optional =
            |value: Option<f32>| u64::from(value.is_some()) << 32 | u64::from(value.unwrap_or(0.0).to_bits());
        let words = [
            u64::from_le_bytes([
                *display as u8,
                *direction as u8,
                u8::from(*wrap),
                *align_items as u8,
                align_self.map_or(255, |align| align as u8),
                *justify as u8,
                *position as u8,
                *overflow_x as u8,
            ]),
            u64::from(*overflow_y as u8) << 32 | u64::from(gap.to_bits()),
            floats(*grow, *shrink),
            floats(padding.top, padding.right),
            floats(padding.bottom, padding.left),
            floats(margin.top, margin.right),
            floats(margin.bottom, margin.left),
            dimension_word(size.width),
            dimension_word(size.height),
            dimension_word(min_size.width),
            dimension_word(min_size.height),
            dimension_word(max_size.width),
            dimension_word(max_size.height),
            dimension_word(*basis),
            optional(inset.top),
            optional(inset.right),
            optional(inset.bottom),
            optional(inset.left),
            optional(*aspect_ratio),
            0,
        ];
        for [first, second] in words.as_chunks::<2>().0 {
            self.pair(*first, *second);
        }
        let Grid {
            columns,
            rows,
            auto_rows,
            column,
            row,
        } = &**grid;
        // Most nodes have no grid at all: one word says so.
        let places = [column, row].map(|place| {
            u64::from(place.start.is_some()) << 48
                | u64::from(place.start.unwrap_or(0).cast_unsigned()) << 32
                | u64::from(place.span)
        });
        let plain = columns.is_empty() && rows.is_empty() && auto_rows.is_empty() && places == [0, 0];
        self.tag(u8::from(!plain));
        if !plain {
            self.tracks(columns);
            self.tracks(rows);
            self.tracks(auto_rows);
            for place in places {
                self.word(place);
            }
        }
    }

    fn style(&mut self, style: &Style) {
        let Style {
            fill,
            foreground,
            border,
            radius,
            typography,
            effects,
        } = style;
        for token in [fill, foreground, border, radius, typography] {
            self.token(token.as_ref());
        }
        let Effects {
            variant,
            elevation,
            motion,
            opacity,
            border_width,
            border_dash,
            border_open,
            corners,
            text,
            text_shift,
            text_spans,
            text_decoration,
            fit,
            sampling,
            focus_ring,
            shown,
            part,
            transform,
            enter,
            travels,
            direction,
            backdrop_blur,
            theme,
        } = &**effects;
        for token in [variant, elevation, motion] {
            self.token(token.as_ref());
        }
        self.tags([
            u8::from(opacity.is_some()) | u8::from(*part) << 1 | text_decoration.bits() << 2,
            opacity.unwrap_or(0),
            u8::from(border_width.is_some()),
            corners.as_ref().map_or(u8::MAX, crate::Corners::bits),
            fit.map_or(u8::MAX, MediaFit::bits),
            focus_ring.map_or(u8::MAX, FocusRing::bits),
            shown.map_or(u8::MAX, Shown::bits),
        ]);
        self.tag(sampling.map_or(u8::MAX, crate::Sampling::bits) ^ u8::from(*travels) << 7);
        self.tag(direction.map_or(u8::MAX, |direction| direction as u8));
        self.word(text.map_or(u64::MAX, |placement| u64::from(placement.bits())));
        for corner in corners.iter().flat_map(crate::Corners::each) {
            if let Some(token) = corner.token() {
                self.token(Some(token));
            }
        }
        if let Some(width) = border_width {
            self.float(width.0);
        }
        if let Some(shift) = text_shift {
            self.tag(1);
            self.float(shift.0);
        }
        if let Some([dash, gap]) = border_dash {
            self.tag(3);
            self.float(dash.0);
            self.float(gap.0);
        }
        for (tag, Transform { x, y, scale, angle }) in [(4, transform), (5, enter)]
            .into_iter()
            .filter_map(|(tag, transform)| transform.map(|transform| (tag, transform)))
        {
            self.tag(tag);
            self.float(x.0);
            self.float(y.0);
            self.float(scale.0);
            if let Some(angle) = angle {
                self.float(angle.0);
            }
        }
        if let Some(opening) = border_open {
            self.tag(7);
            for word in opening.words() {
                self.word(u64::from(word));
            }
        }
        if let Some(blur) = backdrop_blur {
            self.tag(6);
            self.float(blur.0);
        }
        if let Some(theme) = theme {
            self.tag(8);
            self.text(theme);
        }
        for span in text_spans {
            self.tag(2);
            self.number(span.start);
            self.number(span.end);
            self.token(Some(&span.color));
        }
    }

    fn state(&mut self, state: &State) {
        let State {
            disabled,
            checked,
            selected,
            expanded,
            invalid,
            busy,
            value,
            read_only,
        } = state;
        self.tags([
            u8::from(*disabled),
            checked.map_or(255, |checked| checked as u8),
            u8::from(*selected),
            expanded.map_or(255, u8::from),
            u8::from(*invalid),
            u8::from(*busy),
            u8::from(*read_only),
            value.as_ref().map_or(0, |value| match value {
                Value::Text(_) => 1,
                Value::Number(_) => 2,
            }),
        ]);
        match value {
            None => {}
            Some(Value::Text(text)) => self.text(text),
            Some(Value::Number(number)) => self.word(number.to_bits()),
        }
    }

    fn content(&mut self, content: Option<&TextContent>) {
        match content {
            None => self.tag(0),
            Some(TextContent::Literal(text)) => {
                self.tag(1);
                self.text(text);
            }
            Some(TextContent::Message(id)) => {
                self.tag(2);
                self.text(id);
            }
        }
    }

    fn kind(&mut self, kind: &Primitive) {
        match kind {
            Primitive::Container => self.tag(0),
            Primitive::Text(content) => {
                self.tag(1);
                self.content(Some(content));
            }
            Primitive::Image(source) => {
                self.tag(2);
                self.text(source);
            }
            Primitive::Video(source) => {
                self.tag(3);
                self.text(source);
            }
            Primitive::Canvas(source) => {
                self.tag(4);
                self.text(source);
            }
            Primitive::Polyline(line) => {
                self.tag(5);
                self.float(line.width);
                self.tags([
                    u8::from(line.closed),
                    line.cap as u8,
                    u8::from(line.dash.is_some()),
                    u8::from(line.spin.is_some()),
                    line.points_in as u8,
                ]);
                if let Some([dash, gap]) = line.dash {
                    self.floats(dash, gap);
                }
                if let Some(spin) = line.spin {
                    self.number(spin.turn_ms.get());
                    self.number(u32::from(spin.steps.get()));
                }
                self.number(line.points.len() as u32);
                for [x, y] in &line.points {
                    self.floats(*x, *y);
                }
            }
            Primitive::Gradient(gradient) => {
                self.tag(6);
                self.tags([
                    u8::from(gradient.vertical),
                    gradient.shape as u8,
                    u8::from(gradient.angle.is_some()),
                ]);
                self.float(gradient.angle.unwrap_or(0.0));
                self.text(gradient.from.as_str());
                self.text(gradient.to.as_str());
                self.number(gradient.via.len() as u32);
                for stop in &gradient.via {
                    self.text(stop.as_str());
                }
            }
        }
    }
}

fn dimension_word(dimension: Dimension) -> u64 {
    let (tag, value) = match dimension {
        Dimension::Auto => (0, 0.0),
        Dimension::Px(value) => (1, value),
        Dimension::Percent(value) => (2, value),
    };
    tag << 32 | u64::from(value.to_bits())
}

impl Node {
    /// A hash of every field but the children: two nodes with one digest differ at most in what is under them.
    pub fn digest(&self) -> u64 {
        let Self {
            key,
            role,
            kind,
            name,
            description,
            state,
            listens,
            layer,
            layout,
            style,
            cursor,
            forward_focus,
            keeps_focus,
            hold_ms,
            placement,
            overhangs,
            destructive,
            input_mode,
            capitalize,
            pan,
            reveal_focus,
            children: _,
        } = self;
        let mut digest = Digest::default();
        key.digest_into(&mut digest);
        digest.word(
            u64::from(listens.bits()) << 32
                | u64::from(*role as u8) << 24
                | u64::from(*overhangs) << 23
                | u64::from(*destructive) << 22
                | u64::from(*layer as u8) << 16
                | u64::from(cursor.map_or(255, |cursor| cursor as u8)) << 8
                | u64::from(*capitalize as u8) << 5
                | u64::from(*input_mode as u8) << 2
                | u64::from(*keeps_focus) << 1
                | u64::from(forward_focus.is_some()),
        );
        if let Some(target) = forward_focus {
            target.digest_into(&mut digest);
        }
        if let Some(ms) = hold_ms {
            digest.word(u64::from(*ms) | 1 << 32);
        }
        if !placement.is_flow() {
            for word in placement.digest_words() {
                digest.word(word);
            }
        }
        digest.kind(kind);
        digest.content(name.as_ref());
        digest.content(description.as_deref());
        digest.state(state);
        // The layout and the style each in a chain of their own, so the processor can mix the three at once.
        let mut shape = Digest::default();
        shape.layout(layout);
        let mut look = Digest::default();
        look.style(style);
        pan.digest(&mut digest);
        digest.tag(*reveal_focus as u8);
        digest.word(shape.state);
        digest.word(look.state);
        digest.finish()
    }
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
