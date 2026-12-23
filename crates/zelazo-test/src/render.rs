use std::{collections::BTreeMap, sync::Arc};

use zelazo_app::{LaidReads, LaidSizes};
use zelazo_ir::{Code, Diagnostic, Diagnostics, NodeKey, Size, TreeChanges};
use zelazo_layout::{Layout, layout_frame, layout_window_scrolled};
use zelazo_raster_cpu::{Frame, RenderStats, ShapedInk};
use zelazo_scene::{Assets as _, DisplayList, SceneDiff, SceneStats, build_scene_inked};
use zelazo_text::TextMeasure;
use zelazo_theme::Color;

use crate::{
    error::HarnessError,
    harness::{HarnessCore, Raster},
    keyboard_pan::{PAN_ROUNDS, keyboard_pan},
    memory::{carets_of, stale_layout, update_carets, validate, validation_marks},
    reveal::{END_ROUNDS, REVEAL_ROUNDS, Reveal, START_ROUNDS, asked_steps, kept_ends, next_step, text_starts},
    tree::{DamageKind, FrameStats, Kept, damage_kind},
    window_stats::{StageClock, Stages},
};

pub(crate) struct Rendered {
    /// `None` until someone asks for the pixels, when frames are painted on demand.
    pub frame: Option<Frame>,
    pub layout: Layout,
    /// Shared, so that a window can hand the frame to its render thread without copying it.
    pub list: Arc<DisplayList>,
    pub diff: Option<SceneDiff>,
    pub diagnostics: Diagnostics,
    /// Without the counts of the scene, which `Harness::stats` takes from the list when asked.
    pub stats: FrameStats,
    pub background: Color,
    /// The view has a text caret, whether or not this frame shows it.
    pub has_caret: bool,
    size: (u32, u32),
}

/// A view that reads its laid out size is built again when the size changes; this bounds a view whose size keeps
/// changing because of what it builds.
const VIEWPORT_ROUNDS: usize = 3;

/// The laid out size of every node that scrolls and of every node the view measures, and how large the content of
/// every scrolling node is: what `ViewCx::viewport`, `ViewCx::size` and `ViewCx::content` hand to the view. Only the
/// kinds some view has read: a view that reads one first is laid out again within the frame (`VIEWPORT_ROUNDS`).
fn viewports(layout: &Layout, measured: &[NodeKey], reads: LaidReads) -> LaidSizes {
    // Collected and sorted at once: a map built from sorted pairs is filled in one pass instead of searched per key.
    let boxes = if reads.boxes {
        let measured = measured.iter().filter_map(|key| layout.get(key));
        let boxes = layout.scrolling().chain(measured).map(|placed| {
            let size = Size {
                width: placed.rect.width,
                height: placed.rect.height,
            };
            (placed.key.clone(), size)
        });
        boxes.collect()
    } else {
        BTreeMap::new()
    };
    let contents = if reads.contents {
        let contents = layout.scrolling().map(|placed| {
            let content = Size {
                width: placed.rect.width + placed.max_scroll.width,
                height: placed.rect.height + placed.max_scroll.height,
            };
            (placed.key.clone(), content)
        });
        contents.collect()
    } else {
        BTreeMap::new()
    };
    LaidSizes { boxes, contents }
}

impl HarnessCore {
    /// When a running color transition wants its next frame, on the application's clock; `None` when none runs.
    /// A glide after a flick counts too.
    pub fn next_animation_ms(&self) -> Option<u64> {
        self.animation
            .1
            .into_iter()
            .chain(self.next_flight_ms())
            .chain(self.next_edge_ms())
            .chain(self.next_overshoot_ms())
            .min()
    }

    pub(crate) fn animation_due(&self) -> bool {
        self.next_animation_ms()
            .is_some_and(|due| self.runtime.clock().now_ms() >= due)
    }

    /// Everything the measuring of text depends on that is not in the tree: when it changes, no layout is reused.
    fn layout_epoch(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = rustc_hash::FxHasher::default();
        (self.runtime.theme_revision(), self.text.id(), self.fonts_revision).hash(&mut hasher);
        hasher.finish()
    }

    pub(crate) fn render_frame(&mut self) -> Result<(), HarnessError> {
        self.follow_runtime();
        self.sync_pictures();
        static REMEMBER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.runtime.sync_view();
        let views_before = self.runtime.view_us();
        let mut stages = Stages {
            view_us: views_before - self.views_reported_us,
            ..Stages::default()
        };
        let mut clock = StageClock::start();
        let theme = self.runtime.shared_theme();
        let checked = self.raster == Raster::Checked || self.memory_checked;
        // The layout memory places the next frame into the nodes of the last one, once nothing else holds them.
        if let Some(rendered) = self.rendered.as_mut() {
            rendered.layout = Layout::default();
        }
        // `ZELAZO_LAYOUT_MEMORY=0` makes every frame from scratch: the first thing to try on a frame that looks stale.
        if !*REMEMBER.get_or_init(|| std::env::var("ZELAZO_LAYOUT_MEMORY").as_deref() != Ok("0")) {
            self.memory.layout.forget();
            self.memory.scene.forget();
        }
        let epoch = self.layout_epoch();
        let measure = TextMeasure::new(self.text.clone(), Arc::clone(&theme));
        let viewport = Size {
            width: self.width as f32 / self.scale,
            height: self.height as f32 / self.scale,
        };
        let mut rounds = 0;
        let mut revealed = Vec::new();
        let mut panned = 0;
        let mut end_rounds = 0;
        let mut start_rounds = 0;
        let (layout, sources, viewports) = loop {
            let scroll = self.runtime.ui().scroll.iter();
            let scroll = scroll
                .map(|(key, offset)| (key.clone(), (offset.x, offset.y)))
                .collect();
            let told = self.runtime.take_tree_changes();
            let root = self.runtime.node();
            let laid = layout_frame(root, viewport, &measure, &scroll, epoch, &told, &mut self.memory.layout);
            if !told.is_none() || self.memory.moves.is_none() {
                self.memory.moves = Some(self.memory.layout.moves_any());
            }
            let mut layout = laid.layout;
            self.memory.unpainted.then(laid.changes);
            match (&mut self.memory.replaced, laid.placed) {
                (Some(replaced), Some(more)) => replaced.extend(more),
                (replaced, _) => *replaced = None,
            }
            if checked {
                let fresh = layout_window_scrolled(root, viewport, &measure, &scroll);
                if let Some(stale) = stale_layout(&fresh, &layout) {
                    layout.diagnostics.push(stale);
                }
            }
            // A view that reads its laid out size is built again for the new size, and laid out again.
            let viewports = viewports(&layout, &self.runtime.measured(), self.runtime.laid_reads());
            if rounds < VIEWPORT_ROUNDS && self.runtime.viewports_ask_for_a_view(&viewports) {
                rounds += 1;
                drop((layout, laid.sources));
                self.runtime.set_viewports(viewports);
                continue;
            }
            let starts = text_starts(&layout, self.runtime.ui());
            let unheld = self.runtime.ui().unheld_text_starts(&starts);
            if start_rounds < START_ROUNDS && !unheld.is_empty() {
                start_rounds += 1;
                drop((layout, laid.sources));
                self.runtime.ui_mut().hold_text_starts(&starts);
                if unheld.iter().any(|key| self.runtime.view_reads_scroll_of(key)) {
                    self.runtime.refresh();
                }
                continue;
            }
            let ends = kept_ends(&layout, self.runtime.ui());
            let unsettled = self.runtime.ui().unsettled_ends(&ends);
            if end_rounds < END_ROUNDS && !unsettled.is_settled() {
                end_rounds += 1;
                drop((layout, laid.sources));
                self.runtime.ui_mut().settle_ends(&ends);
                let reads = |key| self.runtime.view_reads_scroll_of(key);
                if unsettled.told_otherwise || unsettled.moved.iter().any(reads) {
                    self.runtime.refresh();
                }
                continue;
            }
            match next_step(root, &layout, self.runtime.ui(), self.memory.revealed) {
                Reveal::Scroll(key, offset) if revealed.len() < REVEAL_ROUNDS => {
                    drop((layout, laid.sources));
                    self.runtime.ui_mut().scroll.insert(key.clone(), offset);
                    self.runtime.refresh();
                    revealed.push((key, offset));
                    continue;
                }
                Reveal::Scroll(..) => self.memory.revealed = self.runtime.ui().focus_moves,
                Reveal::Done(moves) => self.memory.revealed = moves,
                Reveal::Wait => {}
            }
            let steps = asked_steps(root, &layout, self.runtime.ui());
            if !steps.is_empty() {
                drop((layout, laid.sources));
                let ui = self.runtime.ui_mut();
                ui.reveals.clear();
                ui.scroll.extend(steps.iter().cloned());
                self.runtime.refresh();
                revealed.extend(steps);
                continue;
            }
            let reads_pan = self.runtime.view_reads_keyboard_pan();
            let pan = if reads_pan {
                keyboard_pan(&layout, self.runtime.ui(), viewport.height)
            } else {
                0.0
            };
            if (pan - self.runtime.ui().keyboard_pan).abs() > 0.5 && panned < PAN_ROUNDS {
                panned += 1;
                drop((layout, laid.sources));
                self.runtime.ui_mut().keyboard_pan = pan;
                self.runtime.refresh();
                continue;
            }
            break (layout, laid.sources, viewports);
        };
        self.views_reported_us = self.runtime.view_us();
        let views_in_rounds = self.views_reported_us - views_before;
        stages.view_us += views_in_rounds;
        stages.layout_us = clock.lap().saturating_sub(views_in_rounds);
        let root = self.runtime.node();
        let interaction = self.runtime.ui().interaction();
        let marks = self.memory.unpainted.marks(sources.len());
        let replaced = self.memory.replaced.as_deref();
        let ink = ShapedInk {
            text: &self.text,
            fonts: epoch,
        };
        let unscaled = self.scale.to_bits() == 1.0_f32.to_bits();
        let mut recycled_list = if unscaled && let Some(spare) = self.memory.spare_list.take() {
            self.memory.scene.recycle(spare)
        } else {
            false
        };
        let mut scene = self.memory.scene.build_from(
            &sources,
            &layout,
            (&theme, &ink),
            &interaction,
            (&self.memory.unpainted, replaced),
        );
        update_carets(&mut self.memory.carets, &sources, marks);
        let validated = validation_marks(&self.memory.unpainted, &layout);
        let mut validation = validate(&mut self.memory.valid, &sources, &layout, validated, checked);
        if checked && self.memory.carets != carets_of(&sources) {
            let message = "the carets kept from the last frame are not the carets of the tree";
            validation.push(Diagnostic::new(Code::StaleMemory, message).hint("report the view that triggers it"));
        }
        drop(sources);
        let fresh = checked.then(|| build_scene_inked(root, &layout, &theme, &interaction, &ink));
        // After the last round the sizes are kept only when that builds no view, or a view whose size depends on
        // what it builds would never settle.
        if !self.runtime.viewports_ask_for_a_view(&viewports) {
            self.runtime.set_viewports(viewports);
        }
        if start_rounds < START_ROUNDS {
            let starts = text_starts(&layout, self.runtime.ui());
            self.runtime.ui_mut().hold_text_starts(&starts);
        }
        // Nodes that did not settle in this frame go on with the next one.
        if end_rounds < END_ROUNDS {
            let ends = kept_ends(&layout, self.runtime.ui());
            self.runtime.ui_mut().settle_ends(&ends);
        }
        self.clamp_scroll_offsets(&layout);
        if let Some(fresh) = fresh {
            let same =
                fresh.list == scene.list && fresh.diagnostics == scene.diagnostics && fresh.motions == scene.motions;
            if !same {
                let message = format!(
                    "the scene kept from the last frame differs from a scene built from scratch{}",
                    first_difference(&fresh.list, &scene.list)
                );
                scene.diagnostics.push(
                    Diagnostic::new(Code::StaleMemory, message)
                        .hint("run with ZELAZO_LAYOUT_MEMORY=0 and report the view that triggers it"),
                );
            }
        }
        let carets = &self.memory.carets;
        let has_caret = !carets.is_empty();
        if self.caret_hidden && has_caret {
            let is_caret = |key: &NodeKey| carets.iter().any(|(_, caret)| caret == key);
            scene.list.commands.retain(|command| !is_caret(&command.key));
        }
        // From here on everything is in physical pixels: the diff, the damage and what the renderers draw.
        if unscaled {
            self.memory.scaled = crate::scaled_list::ScaledList::default();
        } else {
            let spare = (self.memory.spare_list.take())
                .and_then(|list| Arc::try_unwrap(list).ok())
                .map(|list| list.commands);
            recycled_list = spare.is_some();
            let (assets, scale) = (&self.assets, self.scale);
            let rename = |source: &str| assets.scaled_source(source, scale);
            let reference = checked.then(|| {
                let mut reference = scene.list.scaled(scale);
                reference.rename_images(rename);
                reference
            });
            let commands = std::mem::take(&mut scene.list.commands);
            let (scaled, used) = self.memory.scaled.scale(commands, scale, rename, spare);
            scene.list.commands = scaled;
            self.memory.scene.recycle_commands(used);
            if reference.is_some_and(|reference| reference != scene.list) {
                let message = "the list kept at the display's scale differs from the list scaled from scratch";
                scene
                    .diagnostics
                    .push(Diagnostic::new(Code::StaleMemory, message).hint("report the view that triggers it"));
            }
        }
        self.draw_overshoot(&mut scene.list, &layout);
        let now = self.runtime.clock().now_ms();
        self.animation.1 = self.animation.0.apply(&mut scene.list, &scene.motions, now);
        let background = theme.color.get("background").copied().unwrap_or(Color::rgb(0, 0, 0));
        let previous = self.rendered.take();
        self.memory.spare_list = previous.as_ref().map(|previous| Arc::clone(&previous.list));
        let changes = previous
            .as_ref()
            .map(|previous| self.differ.diff(&previous.list, &scene.list));
        let mut diagnostics = Diagnostics::default();
        diagnostics.extend(self.runtime.view_diagnostics().clone());
        diagnostics.extend(validation);
        diagnostics.extend(layout.diagnostics.clone());
        diagnostics.extend(scene.diagnostics);
        let fonts = self.layout_epoch();
        let shown = previous.as_ref().map(|previous| &*previous.list);
        let missing = self.glyphs.missing_glyphs(&scene.list, shown, &self.text, fonts);
        if !missing.is_empty() && self.load_system_fonts_for_missing() {
            return self.render_frame();
        }
        diagnostics.extend(missing);
        // Nothing is painted then, and a GPU that draws the list instead cannot report what it lacks.
        self.media.note(&scene.list, shown);
        if self.raster == Raster::OnDemand {
            diagnostics.extend(self.media.missing(&scene.list, &self.assets));
        }
        let kept_commands = shown.map_or(0, |shown| {
            let pairs = shown.commands.iter().zip(&scene.list.commands);
            pairs.filter(|(before, after)| Arc::ptr_eq(before, after)).count()
        });
        let had_previous = previous.is_some();
        let reusable =
            previous.filter(|previous| previous.background == background && previous.size == (self.width, self.height));
        let reusable_missing = reusable.is_none();
        stages.scene_us = clock.lap();
        let (frame, draw_stats) = match self.raster {
            Raster::OnDemand => (None, RenderStats::default()),
            Raster::Incremental => {
                let (frame, stats) =
                    self.draw_incremental(reusable, changes.as_ref(), &scene.list, background, &mut diagnostics)?;
                (Some(frame), stats)
            }
            Raster::Checked => {
                let drawn = self
                    .renderer
                    .render(&scene.list, self.width, self.height, background, &self.assets)?;
                diagnostics.extend(drawn.diagnostics);
                let (mismatch, repaint_stats) = self.check_partial_repaint(
                    reusable.as_ref(),
                    changes.as_ref(),
                    &scene.list,
                    &drawn.frame,
                    background,
                )?;
                diagnostics.extend(mismatch);
                (Some(drawn.frame), repaint_stats.unwrap_or(drawn.stats))
            }
        };
        stages.raster_us = clock.lap();
        self.stages = stages;
        let mut stats = frame_stats(&layout, changes.as_ref(), &draw_stats, (self.width, self.height));
        stats.kept = Kept {
            changed_nodes: match &self.memory.unpainted {
                TreeChanges::None => 0,
                TreeChanges::Nodes(changed) => changed.iter().filter(|changed| **changed).count(),
                TreeChanges::Spliced(splice) => splice.changed.iter().filter(|changed| **changed).count(),
                TreeChanges::All => layout.nodes().len(),
            },
            solved_nodes: layout.stats.solved,
            placed_nodes: layout.stats.placed,
            kept_commands,
            recycled_list,
        };
        // A new background or size repaints pixels no command covers, which the diff of the commands cannot see.
        if had_previous && reusable_missing {
            self.note_damage((DamageKind::Full, Vec::new()));
        }
        self.note_damage(damage_kind(changes.as_ref()));
        self.rendered = Some(Rendered {
            frame,
            layout,
            list: Arc::new(scene.list),
            diff: changes,
            diagnostics,
            stats,
            background,
            has_caret,
            size: (self.width, self.height),
        });
        self.tell_showing();
        self.runtime.ui_mut().reveals.clear();
        self.frames += 1;
        self.text.with(zelazo_text::TextEngine::end_frame);
        self.memory.unpainted = TreeChanges::None;
        self.memory.replaced = Some(Vec::new());
        for (key, offset) in revealed {
            if self.handles(&key, zelazo_ir::EventKind::Scroll) {
                self.dispatch(
                    &key,
                    &zelazo_app::EventData::Scroll {
                        x: offset.x,
                        y: offset.y,
                    },
                )?;
                self.dirty = true;
            }
        }
        Ok(())
    }

    /// Keeps every stored offset inside what its node can scroll now. Layout clamps when it draws, but an offset left
    /// beyond the end (a "scroll to the end" request) would otherwise jump forward as soon as the content grows.
    fn clamp_scroll_offsets(&mut self, layout: &Layout) {
        let clamped: Vec<(zelazo_ir::NodeKey, zelazo_app::ScrollOffset)> = self
            .runtime
            .ui()
            .scroll
            .iter()
            .filter_map(|(key, offset)| {
                let max = layout.get(key)?.scroll_range();
                let fit = |value: f64, max: f32| {
                    if value.is_finite() {
                        value.clamp(0.0, f64::from(max.max(0.0)))
                    } else {
                        0.0
                    }
                };
                let fitted = zelazo_app::ScrollOffset {
                    x: fit(offset.x, max.width),
                    y: fit(offset.y, max.height),
                };
                (fitted != *offset).then(|| (key.clone(), fitted))
            })
            .collect();
        for (key, offset) in clamped {
            self.runtime.ui_mut().scroll.insert(key, offset);
        }
    }
}

fn frame_stats(layout: &Layout, changes: Option<&SceneDiff>, drawn: &RenderStats, window: (u32, u32)) -> FrameStats {
    let (kind, regions) = damage_kind(changes);
    let area = f64::from(window.0) * f64::from(window.1);
    let repainted: f64 = match kind {
        crate::tree::DamageKind::Initial | crate::tree::DamageKind::Full => area,
        crate::tree::DamageKind::None => 0.0,
        crate::tree::DamageKind::Regions => regions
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
        videos: BTreeMap::new(),
        video_device: None,
    }
}

/// Where a kept list first differs from the one built from scratch, for the message of `StaleMemory`.
fn first_difference(fresh: &DisplayList, kept: &DisplayList) -> String {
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
