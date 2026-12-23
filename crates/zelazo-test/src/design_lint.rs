//! Checks of a built screen for what looks fine in a picture but costs something or is hard to use: work spent on
//! what an opaque node hides, pressable nodes too small for a finger, and text that hardly differs from what is under
//! it. A test runs them over the screens of an application:
//! `assert!(ui.design_lints(&DesignRules::phone())?.is_empty())`.

use std::fmt;

use zelazo_app::App;
use zelazo_ir::{EventKind, Layer};
use zelazo_theme::Color;

use crate::{Harness, HarnessError, TreeNode};

/// A touch target smaller than this in either direction is hard to hit (Material asks 48 dp, Apple 44 pt).
pub const MIN_TOUCH_TARGET: f32 = 44.0;
/// Hidden nodes below this many are not worth a report: a card under a popup.
const MIN_HIDDEN: usize = 8;
/// A covering node hides the window when it takes this share of its area.
const COVERED_SHARE: f32 = 0.95;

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
        }
    }

    /// No least size for the pointer of a desktop, and text that WCAG 2 AA calls readable.
    pub const fn desktop() -> Self {
        Self {
            min_touch_target: 0.0,
            min_hidden: MIN_HIDDEN,
            min_contrast: TEXT_CONTRAST,
        }
    }

    #[must_use]
    pub const fn with_contrast(mut self, least: f64) -> Self {
        self.min_contrast = least;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DesignLint {
    /// An opaque node covers the window and this many visible nodes below it are still built, laid out and painted:
    /// a screen under a full-window sheet is better left out of the view.
    HiddenWork {
        cover: String,
        hidden: usize,
        first: String,
    },
    /// A pressable node (not inside another pressable one) is smaller than the rule in one direction.
    SmallTouchTarget { key: String, width: f32, height: f32 },
    /// Text whose color is too close to the one around its letters, in the frame as it is drawn now. Disabled controls
    /// are left out, as WCAG does, and so is text over a picture, which has no one color under it.
    LowContrast {
        key: String,
        ink: Color,
        ground: Color,
        ratio: f64,
        needed: f64,
    },
}

impl DesignLint {
    /// The node it is about: the covering one for `HiddenWork`.
    pub fn key(&self) -> &str {
        match self {
            Self::HiddenWork { cover: key, .. }
            | Self::SmallTouchTarget { key, .. }
            | Self::LowContrast { key, .. } => key,
        }
    }
}

impl fmt::Display for DesignLint {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HiddenWork { cover, hidden, first } => write!(
                out,
                "{cover} covers the window and hides {hidden} built nodes (first: {first}); leave them out of the view while it is open"
            ),
            Self::LowContrast {
                key,
                ink,
                ground,
                ratio,
                needed,
            } => write!(
                out,
                "the text of {key} is {ink} on {ground}: a contrast of {ratio:.2}, needed {needed}"
            ),
            Self::SmallTouchTarget { key, width, height } => {
                write!(out, "{key} is pressable and only {width:.0} x {height:.0} units")
            }
        }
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

fn inside(inner: &TreeNode, outer: &TreeNode) -> bool {
    let (a, b) = (inner.rect, outer.rect);
    a.x >= b.x - 0.5
        && a.y >= b.y - 0.5
        && a.x + a.width <= b.x + b.width + 0.5
        && a.y + a.height <= b.y + b.height + 0.5
}

impl<A: App> Harness<A> {
    /// The lints of the screen as it is now; empty when it passes.
    pub fn design_lints(&mut self, rules: &DesignRules) -> Result<Vec<DesignLint>, HarnessError> {
        let tree = self.tree()?;
        let scale = tree.window.scale.max(f32::EPSILON);
        let window_area = tree.window.width as f32 / scale * (tree.window.height as f32 / scale);
        let mut found = Vec::new();
        let covers = tree.nodes.iter().filter(|node| {
            node.opaque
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
        Ok(found)
    }
}
