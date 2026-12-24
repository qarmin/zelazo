//! Images there to be tinted that a view shows as pictures of their own colors (`W-RENDER-005`).

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics, Node, Primitive};
use zelazo_layout::Layout;
use zelazo_scene::{Assets, DisplayList, Op};
use zelazo_theme::Color;

/// `places` are where `list` shows media.
pub(crate) fn untinted(
    (list, places): (&DisplayList, &[usize]),
    (root, layout): (&Node, &Layout),
    assets: &dyn Assets,
) -> Diagnostics {
    let mut found = Diagnostics::default();
    for command in places.iter().filter_map(|&place| list.commands.get(place)) {
        let Op::Image { source, tint, .. } = &command.op else {
            continue;
        };
        if *tint != Color::white() || !assets.is_mask(source) {
            continue;
        }
        let node = layout
            .get(&command.key)
            .and_then(|placed| root.at_idx(placed.path.idx()));
        let picture = node.is_some_and(|node| {
            matches!(&node.kind, Primitive::Image(picture) if !picture.is_mask()) && node.style.foreground.is_none()
        });
        if picture {
            let message = format!(
                "{:?} draws the mask {source:?} as it is, in white",
                command.key.as_str()
            );
            found.push(
                Diagnostic::new(Code::UntintedMask, message)
                    .hint("give Element::image the SvgSource itself and not its text, or give the node a foreground")
                    .with("node_key", DataValue::Text(command.key.to_string())),
            );
        }
    }
    found
}
