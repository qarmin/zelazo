//! Painting a laid out frame: on demand, incrementally as a window does, and the check that a partial repaint gives
//! the pixels of a full render.

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{Frame, RenderStats, compare};
use zelazo_scene::{Assets, Damage, DisplayList, SceneDiff};
use zelazo_theme::Color;

use crate::{error::HarnessError, harness::HarnessCore, render::Rendered};

impl HarnessCore {
    /// The current display list drawn by the reference renderer from `assets` instead of the harness's own: a
    /// window's renderer drew it from the pictures and video frames it took then, and live streams moved on since.
    pub fn frame_drawn_from(&mut self, assets: &dyn Assets) -> Result<Frame, HarnessError> {
        self.ensure_frame()?;
        let rendered = self
            .rendered
            .as_ref()
            .ok_or_else(|| HarnessError::NoSuchNode("a rendered frame".to_owned()))?;
        let drawn = self
            .renderer
            .render(&rendered.list, self.width, self.height, rendered.background, assets)?;
        Ok(drawn.frame)
    }

    /// Paints the current display list when the frame was only laid out (`Raster::OnDemand`).
    pub(crate) fn paint_if_missing(&mut self) -> Result<(), HarnessError> {
        let Some(rendered) = self.rendered.as_mut().filter(|rendered| rendered.frame.is_none()) else {
            return Ok(());
        };
        let drawn = self.renderer.render(
            &rendered.list,
            self.width,
            self.height,
            rendered.background,
            &self.assets,
        )?;
        // Missing assets were reported when the frame was laid out.
        for diagnostic in drawn.diagnostics {
            if diagnostic.code != Code::MissingAsset {
                rendered.diagnostics.push(diagnostic);
            }
        }
        rendered.frame = Some(drawn.frame);
        Ok(())
    }

    /// What a window does: the previous frame is kept and only its damaged regions are painted again. Nothing checks
    /// the result against a full render here, every headless test does that for the same scenes.
    pub(crate) fn draw_incremental(
        &mut self,
        previous: Option<Rendered>,
        changes: Option<&SceneDiff>,
        list: &DisplayList,
        background: Color,
        diagnostics: &mut Diagnostics,
    ) -> Result<(Frame, RenderStats), HarnessError> {
        let previous = previous.and_then(|previous| Some((previous.frame?, previous.list)));
        match (previous, changes) {
            (
                Some((frame, _)),
                Some(SceneDiff {
                    damage: Damage::None, ..
                }),
            ) => Ok((frame, RenderStats::default())),
            (
                Some((mut frame, shown)),
                Some(SceneDiff {
                    damage: Damage::Regions(regions),
                    scroll,
                    ..
                }),
            ) => {
                let (found, stats) = self.renderer.repaint_scrolled(
                    &mut frame,
                    (&shown, list),
                    (regions, *scroll),
                    background,
                    &self.assets,
                );
                diagnostics.extend(found);
                Ok((frame, stats))
            }
            _ => {
                let drawn = self
                    .renderer
                    .render(list, self.width, self.height, background, &self.assets)?;
                diagnostics.extend(drawn.diagnostics);
                Ok((drawn.frame, drawn.stats))
            }
        }
    }

    /// Repaints the previous frame with only the damaged regions and demands the same pixels as the full render.
    /// This runs for every frame of every harness test, so a bad damage region is caught wherever it appears.
    pub(crate) fn check_partial_repaint(
        &mut self,
        previous: Option<&Rendered>,
        changes: Option<&SceneDiff>,
        list: &DisplayList,
        full: &Frame,
        background: Color,
    ) -> Result<(Diagnostics, Option<RenderStats>), HarnessError> {
        let (Some(previous), Some(changes)) = (previous, changes) else {
            return Ok((Diagnostics::default(), None));
        };
        // A frame published and not taken yet is in the full render and not in the old pixels, by design.
        if self.viewer.as_ref().is_some_and(zelazo_video::Viewer::has_changes) {
            return Ok((Diagnostics::default(), None));
        }
        let Some(previous_frame) = previous.frame.as_ref() else {
            return Ok((Diagnostics::default(), None));
        };
        let regions: &[Rect] = match &changes.damage {
            Damage::None => &[],
            Damage::Regions(regions) => regions,
            Damage::Full => return Ok((Diagnostics::default(), None)),
        };
        let mut candidate = previous_frame.clone();
        let (_, repaint_stats) = self.renderer.repaint_scrolled(
            &mut candidate,
            (&previous.list, list),
            (regions, changes.scroll),
            background,
            &self.assets,
        );
        let result = compare(&candidate, full, 0)?;
        // Asked once more: a frame published while the regions were repainted is in them and not in the full render.
        let published = self.viewer.as_ref().is_some_and(zelazo_video::Viewer::has_changes);
        if result.is_identical() || published {
            return Ok((Diagnostics::default(), Some(repaint_stats)));
        }
        let within = result.bounds.map_or_default(|at| {
            let area = Rect {
                x: at.x as f32,
                y: at.y as f32,
                width: at.width as f32,
                height: at.height as f32,
            };
            let blamed = crate::repaint_suspects::describe(&previous.list, list, area, regions);
            format!(", within {}x{} at {},{}{blamed}", at.width, at.height, at.x, at.y)
        });
        let message = format!(
            "repainting {} regions gave {} different pixels than a full render{within}",
            regions.len(),
            result.differing
        );
        let diagnostic = Diagnostic::new(Code::RepaintMismatch, message)
            .hint("a command changed outside the regions the diff reported; report the scene that triggers it")
            .with(
                "differing_pixels",
                DataValue::Int(i64::try_from(result.differing).unwrap_or(i64::MAX)),
            );
        let mut found = Diagnostics::default();
        found.push(diagnostic);
        Ok((found, Some(repaint_stats)))
    }
}
