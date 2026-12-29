//! Checks of a built screen for what a user cannot read or use and for work done for nothing: text cut off or drawn over
//! other text, controls nobody can reach, boxes that do not scroll, targets too small for a finger, faint text, hidden
//! or unseen nodes, pictures decoded far larger than they are drawn. A test runs them over the screens of an
//! application: `assert_eq!(ui.design_lints(&DesignRules::phone())?, [])`. They read one finished frame and cost nothing
//! when nobody asks.

mod boxes;
mod contrast;
mod fit;
mod lint;
mod oversized;
mod reach;
mod text;

use zelazo_ir::{EventKind, Layer};
use zelazo_theme::Color;

pub use self::{
    fit::{FitCase, Unfit},
    lint::{DesignLint, LintGroup, LintLevel},
};
use crate::{HarnessError, TreeNode, harness::HarnessCore, tree::WindowInfo};

/// A touch target smaller than this in either direction is hard to hit (Material asks 48 dp, Apple 44 pt).
pub const MIN_TOUCH_TARGET: f32 = 44.0;
/// Hidden nodes below this many are not worth a report: a card under a popup.
const MIN_HIDDEN: usize = 8;
/// A covering node hides the window when it takes this share of its area.
const COVERED_SHARE: f32 = 0.95;
/// Ink with less opacity is hidden on purpose, or on its way in or out.
const FAINT: u8 = 32;
/// What a picture may keep in memory beyond the pixels it is drawn with: icons and thumbnails are not worth a report.
pub const PICTURE_ALLOWANCE: usize = 1 << 20;

/// WCAG 2 AA for text, and for large text: from 24 units, or 18.66 bold.
pub const TEXT_CONTRAST: f64 = 4.5;
pub const LARGE_TEXT_CONTRAST: f64 = 3.0;

zelazo_ir::named_enum! {
    /// The stock [`DesignRules`], by the names `--explore-design` and the protocol take.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum DesignFor: "design rules" {
        Desktop => "desktop",
        Phone => "phone",
    }
}

/// What to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesignRules {
    pub min_touch_target: f32,
    pub min_hidden: usize,
    /// The least WCAG contrast of text against what is painted under it, 1 to look at none; large text may have less
    /// ([`LARGE_TEXT_CONTRAST`]).
    pub min_contrast: f64,
    /// Bytes a picture at least twice as large as it is drawn may waste; `usize::MAX` for a viewer that zooms in.
    pub max_picture_waste: usize,
    /// Tell of what is often meant too ([`LintLevel::Advice`]).
    pub advice: bool,
}

impl From<DesignFor> for DesignRules {
    fn from(stock: DesignFor) -> Self {
        match stock {
            DesignFor::Desktop => Self::desktop(),
            DesignFor::Phone => Self::phone(),
        }
    }
}

impl DesignRules {
    pub const fn phone() -> Self {
        Self {
            min_touch_target: MIN_TOUCH_TARGET,
            min_hidden: MIN_HIDDEN,
            min_contrast: 1.0,
            max_picture_waste: PICTURE_ALLOWANCE,
            advice: false,
        }
    }

    /// No least size for the pointer of a desktop, and text that WCAG 2 AA calls readable.
    pub const fn desktop() -> Self {
        Self {
            min_touch_target: 0.0,
            min_hidden: MIN_HIDDEN,
            min_contrast: TEXT_CONTRAST,
            max_picture_waste: PICTURE_ALLOWANCE,
            advice: false,
        }
    }

    #[must_use]
    pub const fn with_contrast(mut self, least: f64) -> Self {
        self.min_contrast = least;
        self
    }

    #[must_use]
    pub const fn with_advice(mut self) -> Self {
        self.advice = true;
        self
    }

    #[must_use]
    pub const fn with_picture_waste(mut self, most: usize) -> Self {
        self.max_picture_waste = most;
        self
    }
}

fn pressable(node: &TreeNode) -> bool {
    node.visible
        && node.on_screen
        && node.interactive
        && node
            .listens
            .iter()
            .any(|kind| matches!(kind, EventKind::Press | EventKind::PointerDown))
}

/// The dimmed backdrop of a dialog: it keeps presses from the page, which is still seen through it.
fn shows_through(node: &TreeNode) -> bool {
    let fill = node.paint.as_ref().and_then(|paint| paint.fill.as_ref());
    fill.is_some_and(|fill| Color::parse(fill).is_ok_and(|color| color.a < u8::MAX))
}

fn inside(inner: &TreeNode, outer: &TreeNode) -> bool {
    let (a, b) = (inner.rect, outer.rect);
    a.x >= b.x - 0.5
        && a.y >= b.y - 0.5
        && a.x + a.width <= b.x + b.width + 0.5
        && a.y + a.height <= b.y + b.height + 0.5
}

impl HarnessCore {
    /// The lints of the screen as it is now; empty when it passes.
    pub fn design_lints(&mut self, rules: &DesignRules) -> Result<Vec<DesignLint>, HarnessError> {
        let tree = self.tree_painted()?;
        let window_area = tree.window.area().width * tree.window.area().height;
        let mut found = Vec::new();
        let covers = tree.nodes.iter().filter(|node| {
            node.opaque
                && !shows_through(node)
                && node.visible
                && node.layer != Layer::Base
                && node.rect.width * node.rect.height >= window_area * COVERED_SHARE
        });
        for cover in covers {
            let below: Vec<&TreeNode> = tree
                .nodes
                .iter()
                .filter(|node| node.z < cover.z && node.visible && node.on_screen)
                .filter(|node| !cover.path.starts_with(&node.path) && !node.path.starts_with(&cover.path))
                .filter(|node| inside(node, cover))
                .collect();
            if below.len() >= rules.min_hidden {
                found.push(DesignLint::HiddenWork {
                    cover: cover.key.to_string(),
                    hidden: below.len(),
                    first: below.first().map_or_else(String::new, |node| node.key.to_string()),
                });
            }
        }
        for node in tree.nodes.iter().filter(|node| pressable(node)) {
            let in_pressable = node
                .parent
                .and_then(|parent| tree.nodes.get(parent))
                .is_some_and(pressable);
            let (width, height) = (node.rect.width, node.rect.height);
            if !in_pressable && (width < rules.min_touch_target || height < rules.min_touch_target) {
                found.push(DesignLint::SmallTouchTarget {
                    key: node.key.to_string(),
                    width,
                    height,
                });
            }
        }
        if rules.min_contrast > 1.0 {
            found.extend(self.low_contrast(rules.min_contrast)?);
        }
        found.extend(self.oversized_pictures(rules.max_picture_waste)?);
        found.extend(self.out_of_sight());
        found.retain(|lint| rules.advice || lint.level() == LintLevel::Fault);
        Ok(found)
    }

    /// What the layout and the text of the finished frame tell.
    fn out_of_sight(&self) -> Vec<DesignLint> {
        let (Some(layout), Some(rendered)) = (self.hit_layout(), self.rendered.as_ref()) else {
            return Vec::new();
        };
        let window = WindowInfo {
            width: self.width,
            height: self.height,
            scale: self.scale,
        };
        let survey = reach::Survey::new(self.runtime.node(), layout, window.area());
        let mut found = text::lints(&survey, &rendered.list, &self.text, self.scale);
        found.extend(boxes::lints(&survey));
        found
    }
}
