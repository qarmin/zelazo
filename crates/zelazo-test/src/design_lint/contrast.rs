//! How far the color of a text is from the one around its letters, measured in the frame.

use std::{collections::HashMap, iter::successors, sync::Arc};

use zelazo_ir::{Node, NodeKey, Token};
use zelazo_layout::Rect;
use zelazo_raster_cpu::Frame;
use zelazo_scene::{Command, Op, Part, SpanPaint};
use zelazo_text::{DecorationLine, part_bars};
use zelazo_theme::Color;

use super::{
    DesignLint, FAINT, LARGE_TEXT_CONTRAST,
    text::{divided, shaped_of},
};
use crate::{HarnessError, TreeDump, TreeNode, harness::HarnessCore};

const LARGE_SIZE: f32 = 24.0;
const LARGE_BOLD_SIZE: f32 = 18.66;
const BOLD: u16 = 700;
/// The color around the letters takes at least this share of the text's box; less is a picture or a gradient.
const PLAIN_SHARE: f64 = 0.25;
/// Less of a line than this in sight (a row at the edge of a list) is not read; what lies over the edge, a scroll bar or
/// a focus ring, would be taken for its ground.
const READABLE_SHARE: f32 = 0.75;
/// Characters told of a part of a text.
const MOST_OF_PART: usize = 40;

/// Letters of one color and what is known of the ground under them.
struct Reading<'a> {
    node: &'a TreeNode,
    /// The words, of a part of the text in a color of its own.
    part: Option<String>,
    ink: Color,
    needed: f64,
    ground: Ground,
}

enum Ground {
    /// The part's own box behind the letters.
    Filled(Color),
    /// To be looked up in the frame there, in units.
    Under(Rect),
}

impl HarnessCore {
    pub(crate) fn low_contrast(&mut self, least: f64) -> Result<Vec<DesignLint>, HarnessError> {
        let tree = self.tree_painted()?;
        let list = self.shared_display_list()?;
        let scale = tree.window.scale;
        let disabled = disabled_nodes(&tree);
        let shown = tree.nodes.iter().zip(disabled).filter(|(node, disabled)| {
            !disabled && node.text.is_some() && node.visible && node.on_screen && node.covered_by.is_none()
        });
        let shown: HashMap<&NodeKey, &TreeNode> = shown.map(|(node, _)| (&node.key, node)).collect();
        let mut readings = Vec::new();
        for (command, turned) in texts(&list.commands, false) {
            let Some(node) = shown.get(&command.key) else {
                continue;
            };
            readings.extend(self.whole_text(node, command, least));
            // Before the turn, so where its parts lie says nothing about the frame.
            if !turned {
                readings.extend(self.colored_parts(node, command, (least, scale)));
            }
        }
        let frame = self.frame()?;
        let mut found = Vec::new();
        for reading in readings {
            let ground = match reading.ground {
                Ground::Filled(fill) => Some(fill),
                Ground::Under(rect) => ground(frame, rect, scale),
            };
            let Some(ground) = ground else {
                continue;
            };
            let seen = over(reading.ink, ground);
            let ratio = seen.contrast(ground);
            if ratio < reading.needed {
                found.push((reading, seen, ground, ratio));
            }
        }
        let root = self.runtime.node();
        let found = found.into_iter().map(|(reading, seen, ground, ratio)| {
            let Reading { node, ink, needed, .. } = reading;
            let faded_by = faded_by(root, &node.idx).filter(|&(depth, _)| {
                let ground = fill_within(&tree, node, depth).unwrap_or(ground);
                solid(ink).contrast(ground) >= needed
            });
            DesignLint::LowContrast {
                key: node.key.to_string(),
                part: reading.part,
                ink: seen,
                ground,
                ratio,
                needed,
                faded_by: faded_by.map(|(_, key)| key),
            }
        });
        Ok(found.collect())
    }

    /// The letters in the color of the text itself; none when every part has another one.
    fn whole_text<'a>(&self, node: &'a TreeNode, command: &Command, least: f64) -> Option<Reading<'a>> {
        let Op::Text { text, spans, .. } = &command.op else {
            return None;
        };
        let own = |(at, letter): (usize, char)| {
            !letter.is_whitespace() && !spans.iter().any(|span| span.color.is_some() && covers(span, at))
        };
        if !spans.is_empty() && !text.char_indices().any(own) {
            return None;
        }
        Some(Reading {
            node,
            part: None,
            ink: ink(node)?,
            needed: self.needed(node, least),
            ground: Ground::Under(seen_part(node.rect, node.clip)?),
        })
    }

    fn colored_parts<'a>(&self, node: &'a TreeNode, command: &Command, (least, scale): (f64, f32)) -> Vec<Reading<'a>> {
        let Op::Text {
            rect,
            text,
            typography,
            color,
            spans,
            ..
        } = &command.op
        else {
            return Vec::new();
        };
        if spans.is_empty() {
            return Vec::new();
        }
        let Some((shaped, _)) = shaped_of(command, &self.text) else {
            return Vec::new();
        };
        let mut readings = Vec::new();
        for (at, span) in spans.iter().enumerate() {
            let ink = span.color.unwrap_or(*color);
            let fill = span.fill.filter(|fill| fill.a == u8::MAX);
            let covered = spans
                .iter()
                .skip(at + 1)
                .any(|later| later.color.is_some() && later.start <= span.start && later.end >= span.end);
            let looks_other = span.color.is_some() || span.fill.is_some();
            if covered || !looks_other || ink.a < FAINT {
                continue;
            }
            let set = typography
                .parts
                .iter()
                .rfind(|part| part.start <= span.start && part.end >= span.end)
                .map_or((typography.size, typography.weight), |part| (part.size, part.weight));
            let seen = part_bars(&shaped, (rect.x, rect.y), &(span.start..span.end), DecorationLine::Fill)
                .into_iter()
                .find_map(|bar| {
                    let bar = Rect::new(bar.x, bar.y, bar.width, bar.height);
                    seen_part(divided(bar, scale), command.clip.map(|clip| divided(clip, scale)))
                });
            let words = text.get(span.start as usize..span.end as usize);
            if let (Some(seen), Some(words)) = (seen, words) {
                readings.push(Reading {
                    node,
                    part: Some(words.chars().take(MOST_OF_PART).collect()),
                    ink,
                    needed: needed_at((set.0 / scale, set.1), least),
                    ground: fill.map_or(Ground::Under(seen), Ground::Filled),
                });
            }
        }
        readings
    }

    fn needed(&self, node: &TreeNode, least: f64) -> f64 {
        let typography = node
            .typography
            .as_deref()
            .and_then(|token| self.runtime.theme().typography(&Token::from(token)).ok());
        typography.map_or(least, |typography| {
            needed_at((typography.size, typography.weight), least)
        })
    }
}

/// For letters of this size in units and this weight.
fn needed_at((size, weight): (f32, u16), least: f64) -> f64 {
    let large = size >= LARGE_SIZE || (weight >= BOLD && size >= LARGE_BOLD_SIZE);
    if large { least.min(LARGE_TEXT_CONTRAST) } else { least }
}

/// The commands that draw texts, and whether a turned layer holds them.
fn texts(commands: &[Arc<Command>], turned: bool) -> Vec<(&Command, bool)> {
    let mut found = Vec::new();
    for command in commands {
        match &command.op {
            Op::Text { .. } if command.part == Part::Content => found.push((&**command, turned)),
            Op::Turned { commands, .. } => found.extend(texts(commands, true)),
            _ => {}
        }
    }
    found
}

fn covers(span: &SpanPaint, at: usize) -> bool {
    (span.start as usize..span.end as usize).contains(&at)
}

/// For each node, whether it or a node above it is disabled.
fn disabled_nodes(tree: &TreeDump) -> Vec<bool> {
    let mut disabled: Vec<bool> = Vec::with_capacity(tree.nodes.len());
    for node in &tree.nodes {
        let above = node.parent.and_then(|parent| disabled.get(parent).copied());
        disabled.push(node.state.disabled || above.unwrap_or_default());
    }
    disabled
}

/// The node at `idx` or the nearest above it that is drawn faint, and how deep it is.
fn faded_by(root: &Node, idx: &[u32]) -> Option<(usize, String)> {
    let mut around = (0..=idx.len())
        .rev()
        .filter_map(|depth| Some((depth, root.at_idx(idx.get(..depth)?)?)));
    let (depth, faint) = around.find(|(_, node)| node.style.effects.opacity.is_some_and(|percent| percent < 100))?;
    Some((depth, faint.key.to_string()))
}

/// The nearest fill under `node`, no higher than `depth`, as it would be without an opacity: it fades with the text.
fn fill_within(tree: &TreeDump, node: &TreeNode, depth: usize) -> Option<Color> {
    let around = successors(Some(node), |node| tree.nodes.get(node.parent?));
    let mut fills = around
        .take_while(|node| node.idx.len() >= depth)
        .filter_map(|node| Color::parse(node.paint.as_ref()?.fill.as_ref()?).ok());
    fills.find(|fill| fill.a > 0).map(solid)
}

const fn solid(color: Color) -> Color {
    Color { a: u8::MAX, ..color }
}

fn ink(node: &TreeNode) -> Option<Color> {
    let ink = Color::parse(node.paint.as_ref()?.ink.as_ref()?).ok()?;
    (ink.a >= FAINT).then_some(ink)
}

fn seen_part(rect: Rect, clip: Option<Rect>) -> Option<Rect> {
    let seen = match clip {
        Some(clip) => rect.intersect(clip)?,
        None => rect,
    };
    // Across, a few letters are enough; one is about as wide as half the line is high.
    let letters = rect.width.min(rect.height);
    (seen.height >= rect.height * READABLE_SHARE && seen.width >= letters).then_some(seen)
}

/// The most frequent color in `rect`, when it takes enough of it.
fn ground(frame: &Frame, rect: Rect, scale: f32) -> Option<Color> {
    let edge = |place: f32, end: u32| (place * scale).round().clamp(0.0, end as f32) as u32;
    let (left, right) = (edge(rect.x, frame.width()), edge(rect.right(), frame.width()));
    let (top, bottom) = (edge(rect.y, frame.height()), edge(rect.bottom(), frame.height()));
    let mut counts: HashMap<[u8; 4], u32> = HashMap::new();
    for y in top..bottom {
        for pixel in (left..right).filter_map(|x| frame.pixel(x, y)) {
            *counts.entry(pixel).or_default() += 1;
        }
    }
    let total: u32 = counts.values().sum();
    // Of equally frequent colors always the same one, whatever the order of the map.
    let (&[r, g, b, _], &count) = counts.iter().max_by_key(|&(&pixel, &count)| (count, pixel))?;
    (f64::from(count) >= PLAIN_SHARE * f64::from(total)).then_some(Color { r, g, b, a: u8::MAX })
}

/// `ink` as it looks painted over the opaque `ground`.
fn over(ink: Color, ground: Color) -> Color {
    let mix = |ink_part: u8, ground_part: u8| {
        let (part, whole) = (u32::from(ink.a), u32::from(u8::MAX));
        ((u32::from(ink_part) * part + u32::from(ground_part) * (whole - part) + whole / 2) / whole) as u8
    };
    Color {
        r: mix(ink.r, ground.r),
        g: mix(ink.g, ground.g),
        b: mix(ink.b, ground.b),
        a: u8::MAX,
    }
}
