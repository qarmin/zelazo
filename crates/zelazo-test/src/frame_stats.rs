//! What a frame says about itself: its counts, and where a kept list went wrong.

use std::collections::BTreeMap;

use zelazo_layout::{Layout, Rect};
use zelazo_raster_cpu::RenderStats;
use zelazo_scene::{DisplayList, SceneStats};

use crate::{
    cause::FrameCauses,
    tree::{DamageKind, FrameStats, Kept},
};

pub(crate) fn frame_stats(
    layout: &Layout,
    (kind, regions): &(DamageKind, Vec<Rect>),
    drawn: &RenderStats,
    window: (u32, u32),
) -> FrameStats {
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
        damage: *kind,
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
    let at = fresh
        .commands
        .iter()
        .zip(&kept.commands)
        .position(|(fresh, kept)| fresh != kept);
    match at.and_then(|index| Some((index, fresh.commands.get(index)?, kept.commands.get(index)?))) {
        Some((index, fresh, kept)) => {
            let [kept_part, fresh_part] = where_they_differ(&format!("{:?}", kept.op), &format!("{:?}", fresh.op));
            format!(
                ": command {index} kept is of {} ({:?}, clip {:?}) with {kept_part}, from scratch of {} ({:?}, clip {:?}) with {fresh_part}",
                kept.key.as_str(),
                kept.part,
                kept.clip,
                fresh.key.as_str(),
                fresh.part,
                fresh.clip,
            )
        }
        None if fresh.commands.len() != kept.commands.len() => format!(
            ": {} commands kept, {} from scratch",
            kept.commands.len(),
            fresh.commands.len()
        ),
        None => String::new(),
    }
}

/// Two descriptions from shortly before the first letter they differ in.
fn where_they_differ(a: &str, b: &str) -> [String; 2] {
    const BEFORE: usize = 80;
    const SHOWN: usize = 300;
    let same = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    [a, b].map(|text| {
        let part: String = text.chars().skip(same.saturating_sub(BEFORE)).take(SHOWN).collect();
        if same > BEFORE { format!("...{part}") } else { part }
    })
}

#[cfg(test)]
mod tests {
    use super::where_they_differ;

    #[test]
    fn what_differs_is_shown_however_far_into_a_long_command_it_is() {
        let long = "a".repeat(1000);
        let [kept, fresh] = where_they_differ(&format!("{long}, width: 4"), &format!("{long}, width: 5"));
        assert!(kept.starts_with("...aaa") && kept.ends_with("width: 4"), "{kept}");
        assert!(fresh.ends_with("width: 5"), "{fresh}");
        assert_eq!(where_they_differ("Fill 1", "Fill 2"), ["Fill 1", "Fill 2"]);
    }
}
