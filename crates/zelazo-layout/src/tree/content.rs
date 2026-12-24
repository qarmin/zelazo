//! The size of a tree that is not in a window, from what it shows.

use taffy::{AvailableSpace, LayoutInput, LayoutPartialTree, Line, NodeId, RequestedAxis, RunMode, Size, SizingMode};
use zelazo_ir::Room;

use super::{Solving, Tree, slot};
use crate::answers::Asked;

impl Tree {
    /// How large `root` is in `room`, without its margins.
    pub(crate) fn content_size(
        &mut self,
        root: NodeId,
        room: Room,
        measure: impl FnMut(Option<usize>, Asked) -> Size<f32>,
    ) -> Size<f32> {
        self.solve = 1;
        let style = self.styles.get(slot(root)).map_or(&self.no_style, |style| style);
        let stretches = style.size.width.is_auto() && style.max_size.width.is_auto();
        let (space, given) = match room {
            Room::Narrowest => (AvailableSpace::MinContent, None),
            Room::Unlimited => (AvailableSpace::MaxContent, None),
            Room::Width(width) => (AvailableSpace::Definite(width), Some(width)),
        };
        let inputs = LayoutInput {
            run_mode: RunMode::ComputeSize,
            sizing_mode: SizingMode::InherentSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size {
                width: given.filter(|_| stretches),
                height: None,
            },
            known_dimensions_are_definite: Size {
                width: true,
                height: true,
            },
            parent_size: Size {
                width: given,
                height: None,
            },
            available_space: Size {
                width: space,
                height: AvailableSpace::MaxContent,
            },
            vertical_margins_are_collapsible: Line::FALSE,
        };
        let mut solving = Solving {
            tree: self,
            height_free: false,
            measure,
        };
        solving.compute_child_layout(root, inputs).size
    }
}
