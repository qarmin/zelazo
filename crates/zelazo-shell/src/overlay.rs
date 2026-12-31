//! The debug overlay: what the last frame repainted and what it cost, drawn over the window as a few more display
//! list commands. It is never part of a screenshot, because screenshots come from the reference frame.

use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part};
use zelazo_test::{Kept, RenderPath, WindowStats};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Typography};

const DAMAGE: Color = Color::rgba(255, 0, 200, 230);
/// The frame of the node pointed at (`window` with `pick`).
const PICK: Color = Color::rgb(255, 140, 0);
const PICK_WIDTH: f32 = 2.0;
/// The frame of a node with a fault.
const FAULT: Color = Color::rgb(230, 40, 40);
const LEAST_MARK: f32 = 8.0;
const PANEL: Color = Color::rgba(0, 0, 0, 200);
const TEXT: Color = Color::rgb(240, 240, 240);
/// Characters of a line that quotes something.
const LONGEST_LINE: usize = 60;
/// Characters of a line that tells of a fault or of the graphics driver.
const LONGEST_FAULT: usize = 80;
const MARGIN: f32 = 8.0;
const PADDING: f32 = 6.0;
/// More outlines than this say nothing a reader can use; the rest is left out.
const MAX_OUTLINES: usize = 64;

fn milliseconds(micros: u64) -> String {
    format!("{:.2} ms", micros as f64 / 1000.0)
}

fn kilobytes(bytes: u64) -> String {
    format!("{:.1} KB", bytes as f64 / 1024.0)
}

/// What the frame under the overlay is made of and what of it is the frame before: nodes, the ones whose content
/// changed, the ones placed again, and commands with how many of them are the last list's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Made {
    pub kept: Kept,
    pub nodes: usize,
    pub commands: usize,
    /// Why it was drawn (`FrameCauses`).
    pub causes: String,
    /// Frames over a refresh of the display, and the longest of them (`SlowFrames`).
    pub slow: String,
}

/// What a user cannot read or reach, found in this frame.
pub(crate) struct Faults<'a> {
    pub(crate) lines: &'a [String],
    /// Outlines and labels drawn over the window.
    pub(crate) marks: &'a [Rect],
}

/// The lines of the panel, top to bottom.
fn lines(counters: &WindowStats, made: Option<Made>, damage: Option<&[Rect]>) -> Vec<String> {
    let repainted = match damage {
        None => "everything".to_owned(),
        Some([]) => "nothing".to_owned(),
        Some(regions) => format!("{} regions", regions.len()),
    };
    let mut lines = vec![
        format!(
            "frame {}  paint {}  present {}",
            counters.presented_frames + 1,
            milliseconds(counters.last_paint_us),
            milliseconds(counters.last_present_us)
        ),
        format!(
            "slowest paint {}  changed: {repainted}",
            milliseconds(counters.slowest_paint_us)
        ),
        format!(
            "update {}  view {}  layout {}  scene {}  raster {}",
            milliseconds(counters.stages.update_us),
            milliseconds(counters.stages.view_us),
            milliseconds(counters.stages.layout_us),
            milliseconds(counters.stages.scene_us),
            milliseconds(counters.stages.raster_us)
        ),
    ];
    if let (Some(last), Some(slowest)) = (counters.last_gpu_us, counters.slowest_gpu_us) {
        lines.push(format!(
            "gpu {}  slowest gpu {}",
            milliseconds(last),
            milliseconds(slowest)
        ));
    }
    if let Some(made) = made {
        lines.push(format!(
            "nodes {}  changed {}  placed {}  commands {}  kept {}",
            made.nodes, made.kept.changed_nodes, made.kept.placed_nodes, made.commands, made.kept.kept_commands
        ));
        if !made.causes.is_empty() {
            lines.push(format!("drawn for: {}", shortened(&made.causes, LONGEST_LINE)));
        }
        if !made.slow.is_empty() {
            lines.push(made.slow);
        }
    }
    if counters.renderer == RenderPath::Gpu {
        lines.push(format!(
            "quads {}  glyphs {}  calls {}  atlas {}",
            counters.instances, counters.glyphs, counters.draw_calls, counters.atlas_glyphs
        ));
    }
    lines.push(format!(
        "sent {}  total {}  imported frames {}",
        kilobytes(counters.last_uploaded_bytes),
        kilobytes(counters.uploaded_bytes),
        counters.imported_frames
    ));
    lines.push(shortened(
        &format!("{}  {}", counters.renderer, counters.backend),
        LONGEST_FAULT,
    ));
    if let Some(refused) = &counters.last_refusal {
        lines.push(format!("refused: {}", shortened(refused, LONGEST_LINE)));
    }
    lines
}

fn shortened(text: &str, characters: usize) -> String {
    match text.char_indices().nth(characters) {
        Some((end, _)) => format!("{}...", text.get(..end).unwrap_or(text)),
        None => text.to_owned(),
    }
}

/// A finding on two lines at most, parted between words.
fn in_two(text: &str) -> Vec<String> {
    let Some((end, _)) = text.char_indices().nth(LONGEST_FAULT) else {
        return vec![text.to_owned()];
    };
    let parted = text
        .get(..end)
        .and_then(|first| first.rsplit_once(' '))
        .and_then(|(first, _)| Some((first, text.get(first.len() + 1..)?)));
    match parted {
        Some((first, rest)) => vec![first.to_owned(), format!("  {}", shortened(rest, LONGEST_FAULT))],
        None => vec![shortened(text, LONGEST_FAULT)],
    }
}

/// The overlay for a frame that repainted `damage` (`None` is the whole window). The times and counts are those of
/// the frame before, the last one that is finished.
pub(crate) fn overlay(
    counters: &WindowStats,
    made: Option<Made>,
    damage: Option<&[Rect]>,
    faults: &Faults<'_>,
    window: (u32, u32),
    typography: &Typography,
    engine: &SharedText,
) -> DisplayList {
    let (width, height) = (window.0 as f32, window.1 as f32);
    let whole = [Rect::new(0.0, 0.0, width, height)];
    let mut commands = Vec::new();
    for (index, region) in damage.unwrap_or(&whole).iter().take(MAX_OUTLINES).enumerate() {
        commands.push(Command::new(
            NodeKey::new(format!("overlay.damage.{index}")),
            Part::Border,
            None,
            Op::Stroke {
                rect: *region,
                radii: zelazo_scene::Radii::ZERO,
                width: 1.0,
                color: DAMAGE,
            },
        ));
    }
    let mut lines = lines(counters, made, damage);
    lines.extend(faults.lines.iter().flat_map(|line| in_two(line)));
    let widest = engine.with(|engine| {
        lines
            .iter()
            .map(|line| engine.shape(line, typography, None).width)
            .fold(0.0, f32::max)
    });
    let panel_width = (widest.ceil() + 2.0 * PADDING).min((width - 2.0 * MARGIN).max(0.0));
    let panel_height = lines.len() as f32 * typography.line_height + 2.0 * PADDING;
    let panel = clear_corner(panel_width, panel_height, (width, height), faults.marks);
    commands.push(self::panel("overlay.panel", panel));
    for (index, line) in lines.into_iter().enumerate() {
        let rect = Rect::new(
            panel.x + PADDING,
            panel.y + PADDING + index as f32 * typography.line_height,
            // Room to spare, so that rounding never wraps a line the panel was measured for.
            widest.ceil() + PADDING,
            typography.line_height,
        );
        let key = NodeKey::new(format!("overlay.line.{index}"));
        commands.push(text(key, rect, Some(panel), line, typography));
    }
    DisplayList::from_iter(commands)
}

/// The corner of the window where the panel hides the least of the `marks`; the top right one unless another is better.
fn clear_corner(width: f32, height: f32, window: (f32, f32), marks: &[Rect]) -> Rect {
    let right = window.0 - MARGIN - width;
    let bottom = (window.1 - MARGIN - height).max(MARGIN);
    let others = [(right, bottom), (MARGIN, MARGIN), (MARGIN, bottom)];
    let hidden = |panel: Rect| -> f32 {
        let covered = marks.iter().filter_map(|mark| mark.intersect(panel));
        covered.map(|part| part.width * part.height).sum()
    };
    let mut best = Rect::new(right, MARGIN, width, height);
    let mut least = hidden(best);
    for (x, y) in others {
        let panel = Rect::new(x, y, width, height);
        let hides = hidden(panel);
        if hides < least {
            (best, least) = (panel, hides);
        }
    }
    best
}

fn text(key: NodeKey, rect: Rect, clip: Option<Rect>, line: String, typography: &Typography) -> Command {
    let op = Op::Text {
        ink: None,
        wrap: None,
        placement: zelazo_ir::TextPlacement::default(),
        rect,
        text: line,
        typography: typography.clone(),
        color: TEXT,
        spans: Vec::new(),
        decoration: zelazo_ir::TextDecoration::NONE,
        raster: zelazo_theme::TextRaster {
            coverage: zelazo_theme::TextCoverage::Fuller,
            ..zelazo_theme::TextRaster::default()
        },
    };
    Command::new(key, Part::Content, clip, op)
}

fn panel(key: &str, rect: Rect) -> Command {
    let op = Op::Fill {
        rect,
        radii: zelazo_scene::Radii::all(4.0),
        color: PANEL,
    };
    Command::new(NodeKey::new(key), Part::Fill, None, op)
}

/// A node outlined over the frame.
pub(crate) struct Mark {
    /// What its commands are called.
    pub(crate) name: String,
    pub(crate) rect: Rect,
    /// Nothing for one more node with the fault of another.
    pub(crate) label: Option<String>,
    pub(crate) color: Color,
}

/// The node pointed at.
pub(crate) fn picked(rect: Rect, label: String) -> Mark {
    Mark {
        name: "pick".to_owned(),
        rect,
        label: Some(label),
        color: PICK,
    }
}

/// A node with a fault of `DesignLint`. One without a size or outside the window is marked where the window ends.
pub(crate) fn fault(index: usize, rect: Rect, label: Option<String>, window: (u32, u32)) -> Mark {
    let side = |start: f32, length: f32, end: f32| {
        let from = start.clamp(0.0, (end - LEAST_MARK).max(0.0));
        (
            from,
            (start + length).clamp(from + LEAST_MARK, end.max(from + LEAST_MARK)) - from,
        )
    };
    let (x, width) = side(rect.x, rect.width, window.0 as f32);
    let (y, height) = side(rect.y, rect.height, window.1 as f32);
    Mark {
        name: format!("overlay.lint.{index}"),
        rect: Rect::new(x, y, width, height),
        label,
        color: FAULT,
    }
}

/// A frame around a node with its label above it, below it where there is no room above, or inside a node that leaves
/// room on neither side.
pub(crate) fn outline(mark: Mark, window: (u32, u32), typography: &Typography, engine: &SharedText) -> Vec<Command> {
    let Mark {
        name,
        rect,
        label,
        color,
    } = mark;
    let (window_width, window_height) = (window.0 as f32, window.1 as f32);
    let frame = Op::Stroke {
        rect,
        radii: zelazo_scene::Radii::ZERO,
        width: PICK_WIDTH,
        color,
    };
    let mut commands = vec![Command::new(
        NodeKey::new(format!("{name}.frame")),
        Part::Border,
        None,
        frame,
    )];
    let Some(label) = label else {
        return commands;
    };
    let width = engine
        .with(|engine| engine.shape(&label, typography, None).width)
        .ceil()
        + 2.0 * PADDING;
    let height = typography.line_height + PADDING;
    let y = if rect.y >= height {
        rect.y - height
    } else if rect.bottom() + height <= window_height {
        rect.bottom()
    } else {
        rect.y.max(0.0)
    };
    let plate = Rect::new(rect.x.min(window_width - width).max(0.0), y, width, height);
    // Room to spare, so that rounding never wraps the label.
    let line = Rect::new(
        plate.x + PADDING,
        plate.y + PADDING / 2.0,
        width,
        typography.line_height,
    );
    commands.push(panel(&format!("{name}.plate"), plate));
    let key = NodeKey::new(format!("{name}.label"));
    commands.push(text(key, line, Some(plate), label, typography));
    commands
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_finding_goes_on_in_a_second_line_and_ends_there() {
        assert_eq!(in_two("short"), ["short"]);
        let words = "ąb ".repeat(100);
        let lines = in_two(&words);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].chars().count() <= LONGEST_FAULT && lines[0].ends_with("ąb"));
        assert!(lines[1].starts_with("  ąb") && lines[1].ends_with("..."));
        assert_eq!(in_two(&"ą".repeat(300)), [format!("{}...", "ą".repeat(LONGEST_FAULT))]);
    }
}
