//! What a harness reports about its frame: the tree with every node's geometry and the frame's numbers.

use zelazo_ir::Severity;

use crate::{
    error::HarnessError,
    harness::HarnessCore,
    tree::{FrameStats, Kept, TreeDump, TreeInput, WindowInfo, build_tree},
};

impl HarnessCore {
    pub fn tree(&mut self) -> Result<TreeDump, HarnessError> {
        self.ensure_frame()?;
        let diagnostics = self.diagnostics()?;
        let Some(rendered) = self.rendered.as_ref() else {
            return Err(HarnessError::NoSuchNode("a rendered frame".to_owned()));
        };
        let sources = self.runtime.node().preorder(rendered.layout.nodes().len());
        Ok(build_tree(&TreeInput {
            root: self.runtime.node(),
            layout: &rendered.layout,
            ui: self.runtime.ui(),
            text_styles: &zelazo_scene::inherited_text_styles(&sources, &rendered.layout),
            diff: rendered.diff.as_ref(),
            list: &rendered.list,
            diagnostics: &diagnostics,
            window: WindowInfo {
                width: self.width,
                height: self.height,
                scale: self.scale,
            },
            theme: &self.runtime.theme().name,
            language: self.runtime.language(),
        }))
    }

    /// The tree with the colors every node has in this frame (`TreeNode::paint`), so two dumps a few milliseconds
    /// of the clock apart show a transition on its way.
    pub fn tree_painted(&mut self) -> Result<TreeDump, HarnessError> {
        let tree = self.tree()?;
        let Some(rendered) = self.rendered.as_ref() else {
            return Err(HarnessError::NoSuchNode("a rendered frame".to_owned()));
        };
        Ok(tree.painted(&rendered.list))
    }

    pub fn tree_json(&mut self) -> Result<String, HarnessError> {
        Ok(serde_json::to_string_pretty(&self.tree()?)?)
    }

    pub fn stats(&mut self) -> Result<FrameStats, HarnessError> {
        self.ensure_frame()?;
        let diagnostics = self.diagnostics()?;
        let Some(rendered) = self.rendered.as_ref() else {
            return Err(HarnessError::NoSuchNode("a rendered frame".to_owned()));
        };
        let mut stats = rendered.stats.clone();
        stats.causes.clone_from(self.frame_causes());
        stats.scene = rendered.list.stats();
        stats.errors = diagnostics.iter().filter(|d| d.severity == Severity::Error).count();
        stats.warnings = diagnostics.iter().filter(|d| d.severity == Severity::Warning).count();
        stats.window.clone_from(&self.window_stats);
        if let Some(videos) = self.video_hub() {
            stats.videos = crate::video_stats::streams(videos);
            stats.video_device = crate::video_stats::device(videos);
        }
        Ok(stats)
    }

    /// What the last frame took over from the one before it, with how many nodes and commands it has; `None`
    /// before the first frame.
    pub fn last_kept(&self) -> Option<(Kept, usize, usize)> {
        let rendered = self.rendered.as_ref()?;
        Some((rendered.stats.kept, rendered.stats.nodes, rendered.list.commands.len()))
    }

    pub fn stats_json(&mut self) -> Result<String, HarnessError> {
        Ok(serde_json::to_string_pretty(&self.stats()?)?)
    }
}
