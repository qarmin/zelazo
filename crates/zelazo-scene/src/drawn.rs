//! Where the pointer finds nodes drawn away from their boxes (`Style::translate`, `Style::scale`): the transform each
//! is drawn with, as the scene composes it down the tree, for the hit test of the layout.

use zelazo_ir::Node;
use zelazo_layout::{Drawn, Layout, Rect};

use crate::transform::Similarity;

/// The nodes of `root` (laid out as `layout`) drawn away from their boxes, by layout index. A node on its way to a new
/// transform with a motion is found where it will rest.
pub fn drawn_nodes(root: &Node, layout: &Layout) -> Vec<(usize, Drawn)> {
    if !moves_any(root) {
        return Vec::new();
    }
    let placed = layout.nodes();
    let sources = root.preorder(placed.len());
    if sources.len() != placed.len() {
        return Vec::new();
    }
    // Per node: its transform after every one above, the turns above it and the clip holding the outermost moved
    // node from outside.
    let mut chain: Vec<(Similarity, Option<Drawn>, Option<Option<Rect>>)> = Vec::with_capacity(placed.len());
    let mut found = Vec::new();
    for (source, node) in sources.iter().zip(placed) {
        let (outer, turned, kept) =
            node.parent
                .and_then(|parent| chain.get(parent).copied())
                .unwrap_or((Similarity::IDENTITY, None, None));
        let own = source.style.effects.transform;
        let transform = outer.then_after(own.map_or(Similarity::IDENTITY, |own| Similarity::of_box(own, node.rect)));
        let turned = if let Some(zelazo_ir::Px(angle)) = own.and_then(|own| own.angle) {
            let center = transform.point([
                node.rect.x + node.rect.width / 2.0,
                node.rect.y + node.rect.height / 2.0,
            ]);
            Some(then(turned.unwrap_or(STILL), about(angle, center)))
        } else {
            turned
        };
        let clip_above = kept.or_else(|| (!transform.is_identity() || turned.is_some()).then_some(node.clip));
        if !transform.is_identity() || turned.is_some() {
            let moved = Drawn {
                scale: transform.scale,
                angle: 0.0,
                x: transform.x,
                y: transform.y,
                clip_above: clip_above.flatten(),
            };
            found.push((node.index, turned.map_or(moved, |turned| then(turned, moved))));
        }
        chain.push((transform, turned, clip_above));
    }
    found
}

const STILL: Drawn = Drawn {
    scale: 1.0,
    angle: 0.0,
    x: 0.0,
    y: 0.0,
    clip_above: None,
};

/// Turned by `angle` degrees about `[x, y]`.
fn about(angle: f32, [x, y]: [f32; 2]) -> Drawn {
    let [turned_x, turned_y] = crate::turn::turned_point([0.0, 0.0], angle, [x, y]);
    Drawn {
        angle,
        x: turned_x,
        y: turned_y,
        ..STILL
    }
}

/// `inner`, then `outer`; with the clip of `inner`.
fn then(outer: Drawn, inner: Drawn) -> Drawn {
    let at = outer.point(zelazo_layout::Point { x: inner.x, y: inner.y });
    Drawn {
        scale: outer.scale * inner.scale,
        angle: outer.angle + inner.angle,
        x: at.x,
        y: at.y,
        clip_above: inner.clip_above,
    }
}

/// Whether a node of the tree has a transform: most trees have none, and then nothing is listed and no transform is
/// composed for every node of every layout.
pub fn moves_any(node: &Node) -> bool {
    node.style.effects.transform.is_some() || node.children.iter().any(moves_any)
}
