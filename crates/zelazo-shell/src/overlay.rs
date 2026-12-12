//! The debug overlay: what the last frame repainted and what it cost, drawn over the window as a few more display
//! list commands. It is never part of a screenshot, because screenshots come from the reference frame.

use zelazo_ir::NodeKey;
use zelazo_layout::Rect;
use zelazo_scene::{Command, DisplayList, Op, Part};
use zelazo_test::{Kept, RenderPath, WindowStats};
use zelazo_text::SharedText;
use zelazo_theme::{Color, Typography};

const DAMAGE: Color = Color::rgba(255, 0, 200, 230);
const PANEL: Color = Color::rgba(0, 0, 0, 200);
const TEXT: Color = Color::rgb(240, 240, 240);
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub kept: Kept,
    pub nodes: usize,
    pub commands: usize,
}

/// The lines of the panel, top to bottom.
pub fn lines(counters: &WindowStats, made: Option<Made>, damage: Option<&[Rect]>) -> Vec<String> {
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
            "view {}  layout {}  scene {}  raster {}",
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
    lines.push(format!("{}  {}", counters.renderer, counters.backend));
    if let Some(refused) = &counters.last_refusal {
        lines.push(format!("refused: {}", shortened(refused, 60)));
    }
    lines
}

fn shortened(text: &str, characters: usize) -> String {
    match text.char_indices().nth(characters) {
        Some((end, _)) => format!("{}...", text.get(..end).unwrap_or(text)),
        None => text.to_owned(),
    }
}

/// The overlay for a frame that repainted `damage` (`None` is the whole window). The times and counts are those of
/// the frame before, the last one that is finished.
pub fn overlay(
    counters: &WindowStats,
    made: Option<Made>,
    damage: Option<&[Rect]>,
    window: (u32, u32),
    typography: &Typography,
    text: &SharedText,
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
    let lines = lines(counters, made, damage);
    let widest = text.with(|engine| {
        lines
            .iter()
            .map(|line| engine.shape(line, typography, None).width)
            .fold(0.0, f32::max)
    });
    let panel_width = (widest.ceil() + 2.0 * PADDING).min((width - 2.0 * MARGIN).max(0.0));
    let panel = Rect::new(
        width - MARGIN - panel_width,
        MARGIN,
        panel_width,
        lines.len() as f32 * typography.line_height + 2.0 * PADDING,
    );
    commands.push(Command::new(
        NodeKey::new("overlay.panel"),
        Part::Fill,
        None,
        Op::Fill {
            rect: panel,
            radii: zelazo_scene::Radii::all(4.0),
            color: PANEL,
        },
    ));
    for (index, line) in lines.into_iter().enumerate() {
        let rect = Rect::new(
            panel.x + PADDING,
            panel.y + PADDING + index as f32 * typography.line_height,
            // Room to spare, so that rounding never wraps a line the panel was measured for.
            widest.ceil() + PADDING,
            typography.line_height,
        );
        commands.push(Command::new(
            NodeKey::new(format!("overlay.line.{index}")),
            Part::Content,
            Some(panel),
            Op::Text {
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
            },
        ));
    }
    DisplayList::from_iter(commands)
}
