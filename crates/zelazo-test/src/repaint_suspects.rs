//! Which commands to blame when a partial repaint does not give the pixels of a full render.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
};

use zelazo_layout::Rect;
use zelazo_scene::{DisplayList, Op, Part};

/// At most this many commands are named, so a diagnostic stays readable.
const MAX_NAMED: usize = 8;

/// The commands drawing into `area` (pixels of the frame) that are new, changed or gone since `shown` and lie outside
/// every repainted region, or, when nothing in the list changed there, the images drawn there: a picture behind an
/// unchanged command changed.
pub(crate) fn describe(shown: &DisplayList, list: &DisplayList, area: Rect, regions: &[Rect]) -> String {
    let before: HashMap<(&str, Part), u64> = shown
        .intersecting(area)
        .map(|command| ((command.key.as_str(), command.part), command.hash))
        .collect();
    let repainted = |bounds: Option<Rect>| {
        bounds.is_some_and(|bounds| regions.iter().any(|region| region.intersect(bounds).is_some()))
    };
    let mut named = Vec::new();
    let mut seen = HashSet::new();
    for command in list.intersecting(area) {
        let id = (command.key.as_str(), command.part);
        seen.insert(id);
        let change = match before.get(&id) {
            None => "new",
            Some(hash) if *hash != command.hash => "changed",
            Some(_) => continue,
        };
        let damaged = if repainted(command.bounds()) {
            ""
        } else {
            ", not repainted"
        };
        named.push(format!("{} {:?} ({change}{damaged})", id.0, id.1));
    }
    for command in shown.intersecting(area) {
        let id = (command.key.as_str(), command.part);
        if !seen.contains(&id) {
            let damaged = if repainted(command.bounds()) {
                ""
            } else {
                ", not repainted"
            };
            named.push(format!("{} {:?} (gone{damaged})", id.0, id.1));
        }
    }
    if named.is_empty() {
        let images: Vec<&str> = list
            .intersecting(area)
            .filter_map(|command| match &command.op {
                Op::Image { source, .. } => Some(source.as_str()),
                _ => None,
            })
            .collect();
        return if images.is_empty() {
            "; no command there changed".to_owned()
        } else {
            format!(
                "; no command there changed, so a picture did: {}",
                images.iter().take(MAX_NAMED).copied().collect::<Vec<_>>().join(", ")
            )
        };
    }
    let mut out = String::from("; changed there: ");
    out.push_str(&named.iter().take(MAX_NAMED).cloned().collect::<Vec<_>>().join(", "));
    if named.len() > MAX_NAMED {
        let _ = write!(out, " and {} more", named.len() - MAX_NAMED);
    }
    out
}

#[cfg(test)]
mod tests {
    use zelazo_ir::{MediaFit, NodeKey, Sampling};
    use zelazo_scene::{Command, Radii};
    use zelazo_theme::Color;

    use super::*;

    const AREA: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };

    fn fill(key: &str, color: Color) -> Command {
        let op = Op::Fill {
            rect: AREA,
            radii: Radii::default(),
            color,
        };
        Command::new(NodeKey::new(key), Part::Fill, None, op)
    }

    fn image(key: &str) -> Command {
        let op = Op::Image {
            rect: AREA,
            source: "icon.svg".to_owned(),
            fit: MediaFit::default(),
            tint: Color::white(),
            sampling: Sampling::default(),
        };
        Command::new(NodeKey::new(key), Part::Content, None, op)
    }

    #[test]
    fn a_changed_command_outside_the_repainted_regions_is_named() {
        let shown: DisplayList = [fill("a", Color::rgb(255, 0, 0)), fill("b", Color::white())]
            .into_iter()
            .collect();
        let list: DisplayList = [fill("a", Color::rgb(0, 0, 255)), fill("c", Color::white())]
            .into_iter()
            .collect();
        let text = describe(&shown, &list, AREA, &[]);
        assert_eq!(
            text,
            "; changed there: a Fill (changed, not repainted), c Fill (new, not repainted), b Fill (gone, not repainted)"
        );
        assert!(!describe(&shown, &list, AREA, &[AREA]).contains("not repainted"));
    }

    #[test]
    fn with_nothing_changed_the_pictures_drawn_there_are_named() {
        let list: DisplayList = [image("icon")].into_iter().collect();
        let text = describe(&list, &list, AREA, &[]);
        assert_eq!(text, "; no command there changed, so a picture did: icon.svg");
    }
}
