//! How far the color of a text is from the one around its letters, measured in the frame.

use std::collections::HashMap;

use zelazo_ir::Token;
use zelazo_layout::Rect;
use zelazo_raster_cpu::Frame;
use zelazo_theme::Color;

use super::{DesignLint, FAINT, LARGE_TEXT_CONTRAST};
use crate::{HarnessError, TreeDump, TreeNode, harness::HarnessCore};

const LARGE_SIZE: f32 = 24.0;
const LARGE_BOLD_SIZE: f32 = 18.66;
const BOLD: u16 = 700;
/// The color around the letters takes at least this share of the text's box; less is a picture or a gradient.
const PLAIN_SHARE: f64 = 0.25;
/// Less of a line than this in sight (a row at the edge of a list) is not read; what lies over the edge, a scroll bar or
/// a focus ring, would be taken for its ground.
const READABLE_SHARE: f32 = 0.75;

impl HarnessCore {
    pub(crate) fn low_contrast(&mut self, least: f64) -> Result<Vec<DesignLint>, HarnessError> {
        let tree = self.tree_painted()?;
        let scale = tree.window.scale;
        let disabled = disabled_nodes(&tree);
        let shown = tree.nodes.iter().zip(disabled).filter(|(node, disabled)| {
            !disabled && node.text.is_some() && node.visible && node.on_screen && node.covered_by.is_none()
        });
        let shown: Vec<(&TreeNode, Color, f64)> = shown
            .filter_map(|(node, _)| Some((node, ink(node)?, self.needed(node, least))))
            .collect();
        let frame = self.frame()?;
        let found = shown.into_iter().filter_map(|(node, ink, needed)| {
            let ground = ground(frame, seen_part(node)?, scale)?;
            let ink = over(ink, ground);
            let ratio = ink.contrast(ground);
            (ratio < needed).then(|| DesignLint::LowContrast {
                key: node.key.to_string(),
                ink,
                ground,
                ratio,
                needed,
            })
        });
        Ok(found.collect())
    }

    fn needed(&self, node: &TreeNode, least: f64) -> f64 {
        let typography = node
            .typography
            .as_deref()
            .and_then(|token| self.runtime.theme().typography(&Token::from(token)).ok());
        let large = typography.is_some_and(|typography| {
            typography.size >= LARGE_SIZE || (typography.weight >= BOLD && typography.size >= LARGE_BOLD_SIZE)
        });
        if large { least.min(LARGE_TEXT_CONTRAST) } else { least }
    }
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

fn ink(node: &TreeNode) -> Option<Color> {
    let ink = Color::parse(node.paint.as_ref()?.ink.as_ref()?).ok()?;
    (ink.a >= FAINT).then_some(ink)
}

fn seen_part(node: &TreeNode) -> Option<Rect> {
    let seen = match node.clip {
        Some(clip) => node.rect.intersect(clip)?,
        None => node.rect,
    };
    // Across, a few letters are enough; one is about as wide as half the line is high.
    let letters = node.rect.width.min(node.rect.height);
    (seen.height >= node.rect.height * READABLE_SHARE && seen.width >= letters).then_some(seen)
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
