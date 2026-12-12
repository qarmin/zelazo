//! The block and flexbox algorithms read the same styles as the core.

use taffy::{
    BlockContext, LayoutBlockContainer, LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTree, NodeId,
    Size, Style,
};

use super::Solving;
use crate::answers::Asked;

impl<M> LayoutBlockContainer for Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    type BlockContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_block_container_style(&self, node: NodeId) -> &Style {
        self.get_core_container_style(node)
    }

    fn get_block_child_style(&self, child: NodeId) -> &Style {
        self.get_core_container_style(child)
    }

    fn compute_block_child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_context: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.child_layout(node, inputs, block_context)
    }
}

impl<M> LayoutFlexboxContainer for Solving<'_, M>
where
    M: FnMut(Option<usize>, Asked) -> Size<f32>,
{
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, node: NodeId) -> &Style {
        self.get_core_container_style(node)
    }

    fn get_flexbox_child_style(&self, child: NodeId) -> &Style {
        self.get_core_container_style(child)
    }
}
