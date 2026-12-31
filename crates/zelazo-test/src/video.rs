use std::{collections::BTreeMap, sync::Arc};

use zelazo_ir::{Code, DataValue, Diagnostic};
use zelazo_layout::Rect;
use zelazo_raster_cpu::{compare, missing_assets};
use zelazo_scene::{Assets, Command, DisplayList, Op, Rgba8Image};
use zelazo_video::{Showing, VideoFrame, Videos, Viewer};

use crate::{
    cause::Reason,
    error::HarnessError,
    harness::{HarnessCore, Raster},
    tree::DamageKind,
};

/// The application's assets with live video streams in front of them.
pub(crate) struct HarnessAssets {
    pub assets: Box<dyn Assets>,
    pub videos: Option<Videos>,
}

impl Assets for HarnessAssets {
    fn image(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.assets.image(source)
    }

    fn video_frame(&self, source: &str) -> Option<Arc<VideoFrame>> {
        self.videos
            .as_ref()
            .and_then(|videos| videos.latest(source))
            .or_else(|| self.assets.video_frame(source))
    }

    fn video_waiting(&self, source: &str) -> bool {
        match &self.videos {
            Some(videos) => videos.waiting(source),
            None => self.assets.video_waiting(source),
        }
    }

    fn canvas(&self, source: &str) -> Option<Arc<Rgba8Image>> {
        self.assets.canvas(source)
    }

    fn is_mask(&self, source: &str) -> bool {
        self.assets.is_mask(source)
    }

    fn scaled_source(&self, source: &str, factor: f32) -> Option<String> {
        self.assets.scaled_source(source, factor)
    }
}

/// Where the videos of `sources` are drawn, clipped, in the physical pixels of the list.
fn video_regions(list: &DisplayList, sources: &[String], window: Rect) -> Vec<Rect> {
    list.commands
        .iter()
        .filter_map(|command| match &command.op {
            Op::Video { rect, source, .. } if sources.contains(source) => {
                let visible = command.clip.map_or(Some(*rect), |clip| rect.intersect(clip))?;
                visible.intersect(window).filter(|r| !r.is_empty())
            }
            _ => None,
        })
        .collect()
}

/// The streams `commands` draw with some part inside `window`, each with the largest size its picture (`size` of the
/// stream's frame, fitted into its box) is drawn at. A turned layer on screen counts all of its videos as shown (its
/// commands are upright, before the turn).
fn showing_in(
    commands: &[Arc<Command>],
    window: Option<Rect>,
    size: &dyn Fn(&str) -> Option<(u32, u32)>,
    showing: &mut BTreeMap<String, Showing>,
) {
    for command in commands {
        let on_screen = |rect: Rect| {
            command
                .clip
                .map_or(Some(rect), |clip| rect.intersect(clip))
                .and_then(|visible| window.map_or(Some(visible), |window| visible.intersect(window)))
                .is_some_and(|visible| !visible.is_empty())
        };
        match &command.op {
            Op::Video { rect, source, fit, .. } if on_screen(*rect) => {
                let [_, _, width, height] = size(source).map_or([0.0, 0.0, rect.width, rect.height], |size| {
                    fit.place([rect.x, rect.y, rect.width, rect.height], size)
                });
                let shown = Showing::Visible {
                    width: width.round() as u32,
                    height: height.round() as u32,
                };
                let entry = showing.entry(source.clone()).or_default();
                *entry = entry.larger(shown);
            }
            Op::Turned { rect, commands, .. } if on_screen(*rect) => showing_in(commands, None, size, showing),
            _ => {}
        }
    }
}

impl HarnessCore {
    /// Tells the decoders of the video hub where the frame just built shows their streams.
    pub(crate) fn tell_showing(&self) {
        let (Some(videos), Some(viewer)) = (&self.assets.videos, &self.viewer) else {
            return;
        };
        let mut showing = BTreeMap::new();
        match (self.occluded, &self.rendered) {
            (true, _) => {}
            (false, Some(rendered)) => {
                let window = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
                let size = |source: &str| videos.latest(source).map(|frame| frame.displayed_size());
                showing_in(&rendered.list.commands, Some(window), &size, &mut showing);
            }
            (false, None) => return,
        }
        viewer.set_showing(showing);
    }

    /// Tells the views the shown size of the newest frame of every stream they asked about (`ViewCx::picture_size`);
    /// whether that built the view again.
    pub(crate) fn sync_pictures(&mut self) -> bool {
        let read = self.runtime.pictures_read();
        if read.is_empty() {
            return false;
        }
        let sizes = read
            .into_iter()
            .filter_map(|source| {
                let size = self.assets.video_frame(&source)?.displayed_size();
                Some((source, size))
            })
            .collect();
        self.runtime.set_picture_sizes(sizes)
    }

    /// The window was minimized or covered whole (`true`), or can be seen again: decoders hear that every stream is
    /// hidden until then, and the application at once (`WindowState::hidden`), as no frame is drawn that would tell it.
    pub fn set_occluded(&mut self, occluded: bool) {
        if self.occluded == occluded {
            return;
        }
        self.occluded = occluded;
        self.tell_showing();
        self.tell_window();
    }

    /// Live video streams: their newest frames win over the assets, and `take_video_frames` shows new ones.
    #[must_use]
    pub fn videos(mut self, videos: Videos) -> Self {
        self.set_videos(videos);
        self
    }

    /// Every open window of the harness becomes a viewer of `videos`.
    pub fn set_videos(&mut self, videos: Videos) {
        self.viewer = Some(videos.viewer());
        for pane in &mut self.panes {
            pane.watch(&videos);
        }
        self.assets.videos = Some(videos);
        self.dirty.add(Reason::Media);
    }

    pub fn video_hub(&self) -> Option<&Videos> {
        self.assets.videos.as_ref()
    }

    /// The active window's end of the video hub: what it takes, shows and presents.
    pub fn video_viewer(&self) -> Option<&Viewer> {
        self.viewer.as_ref()
    }

    /// Takes the streams that have new frames and repaints only where they are shown: the view is not built again
    /// and the display list stays, so a playing video costs its own rectangles and nothing else. Decoders hear the
    /// sizes the new frames are drawn at before the take wakes them. Returns how many regions were damaged.
    pub fn take_video_frames(&mut self) -> Result<usize, HarnessError> {
        if !self.viewer.as_ref().is_some_and(Viewer::has_changes) {
            return Ok(0);
        }
        // The frame is made first, with the new pictures in it, so the check of its partial repaint knows they are pending.
        self.ensure_frame()?;
        // A decoder woken by the take decodes its next frame at the size the frames it gets now are drawn at.
        self.tell_showing();
        let changed = self.viewer.as_ref().map_or_default(Viewer::take_changed);
        // A stream whose picture changed shape builds the views that follow it, then the frame is made whole.
        let reshaped = self.sync_pictures();
        self.dirty.add_if(reshaped, Reason::Media);
        self.ensure_frame()?;
        let window = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
        let Some(rendered) = self.rendered.as_mut() else {
            return Ok(0);
        };
        let regions = video_regions(&rendered.list, &changed, window);
        if regions.is_empty() {
            return Ok(0);
        }
        self.causes.unshown_new_picture();
        // A stream that ended shows the placeholder now, one that came back does not.
        rendered
            .diagnostics
            .retain(|diagnostic| diagnostic.code != Code::MissingAsset);
        rendered
            .diagnostics
            .extend(missing_assets(&rendered.list, &self.assets));
        match self.raster {
            Raster::OnDemand => rendered.frame = None,
            Raster::Incremental => {
                if let Some(frame) = rendered.frame.as_mut() {
                    self.renderer
                        .repaint(frame, &rendered.list, &regions, rendered.background, &self.assets);
                }
            }
            Raster::Checked => {
                let drawn = self.renderer.render(
                    &rendered.list,
                    self.width,
                    self.height,
                    rendered.background,
                    &self.assets,
                )?;
                if let Some(mut repainted) = rendered.frame.take() {
                    self.renderer.repaint(
                        &mut repainted,
                        &rendered.list,
                        &regions,
                        rendered.background,
                        &self.assets,
                    );
                    let result = compare(&repainted, &drawn.frame, 0)?;
                    if !result.is_identical() {
                        let message = format!(
                            "repainting {} video regions gave {} different pixels than a full render",
                            regions.len(),
                            result.differing
                        );
                        rendered
                            .diagnostics
                            .push(Diagnostic::new(Code::RepaintMismatch, message).with(
                                "differing_pixels",
                                DataValue::Int(i64::try_from(result.differing).unwrap_or(i64::MAX)),
                            ));
                    }
                }
                rendered.frame = Some(drawn.frame);
            }
        }
        let area = f64::from(self.width) * f64::from(self.height);
        let repainted: f64 = regions.iter().map(|r| f64::from(r.width) * f64::from(r.height)).sum();
        rendered.stats.damage = DamageKind::Regions;
        rendered.stats.damage_regions = regions.len();
        rendered.stats.damage_area_percent = if area > 0.0 {
            (repainted * 100.0 / area).min(100.0)
        } else {
            0.0
        };
        let count = regions.len();
        self.note_damage((DamageKind::Regions, regions));
        self.frames += 1;
        Ok(count)
    }
}
