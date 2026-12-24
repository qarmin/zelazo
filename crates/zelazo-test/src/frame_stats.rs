//! What a frame says about itself: its counts, and where a kept list went wrong.

use std::collections::BTreeMap;

use zelazo_layout::Layout;
use zelazo_raster_cpu::RenderStats;
use zelazo_scene::{DisplayList, SceneDiff, SceneStats};

use crate::{
    cause::FrameCauses,
    tree::{DamageKind, FrameStats, Kept, damage_kind},
};

pub(crate) fn frame_stats(
    layout: &Layout,
    changes: Option<&SceneDiff>,
    drawn: &RenderStats,
    window: (u32, u32),
) -> FrameStats {
    let (kind, regions) = damage_kind(changes);
    let area = f64::from(window.0) * f64::from(window.1);
    let repainted: f64 = match kind {
        DamageKind::Initial | DamageKind::Full => area,
        DamageKind::None => 0.0,
        DamageKind::Regions => regions
            .iter()
            .map(|r| f64::from(r.width) * f64::from(r.height))
            .sum::<f64>()
            .min(area),
    };
    FrameStats {
        format: crate::tree::TREE_FORMAT,
        nodes: layout.nodes().len(),
        scene: SceneStats::default(),
        drawn: drawn.drawn,
        skipped: drawn.skipped,
        glyphs: drawn.glyphs,
        damage: kind,
        damage_regions: regions.len(),
        damage_area_percent: if area > 0.0 { repainted * 100.0 / area } else { 0.0 },
        errors: 0,
        warnings: 0,
        window: None,
        kept: Kept::default(),
        causes: FrameCauses::default(),
        views: Vec::new(),
        videos: BTreeMap::new(),
        video_device: None,
    }
}

/// Where a kept list first differs from the one built from scratch, for the message of `StaleMemory`.
pub(crate) fn first_difference(fresh: &DisplayList, kept: &DisplayList) -> String {
    let short = |command: &zelazo_scene::Command| format!("{command:?}").chars().take(400).collect::<String>();
    let at = fresh
        .commands
        .iter()
        .zip(&kept.commands)
        .position(|(fresh, kept)| fresh != kept);
    match at.and_then(|index| Some((index, fresh.commands.get(index)?, kept.commands.get(index)?))) {
        Some((index, fresh, kept)) => format!(
            ": command {index} kept is {}, from scratch {}",
            short(kept),
            short(fresh)
        ),
        None if fresh.commands.len() != kept.commands.len() => format!(
            ": {} commands kept, {} from scratch",
            kept.commands.len(),
            fresh.commands.len()
        ),
        None => String::new(),
    }
}
