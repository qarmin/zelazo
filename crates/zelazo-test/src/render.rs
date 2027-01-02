use std::{collections::BTreeMap, sync::Arc};

use zelazo_app::{BuildCause, LaidReads, LaidSizes};
use zelazo_ir::{Code, Diagnostic, Diagnostics, NodeKey, Size, TreeChanges};
use zelazo_layout::{Layout, layout_frame, layout_window_scrolled};
use zelazo_raster_cpu::{Frame, RenderStats, ShapedInk};
use zelazo_scene::{Assets as _, DisplayList, SceneDiff, build_scene_inked};
use zelazo_text::TextMeasure;
use zelazo_theme::Color;

use crate::{
    error::HarnessError,
    frame_stats::{first_difference, frame_stats},
    harness::{HarnessCore, Raster},
    in_view::{listens_for_view, seen_nodes},
    keyboard_pan::{PAN_ROUNDS, keyboard_pan},
    memory::{is_caret, nodes_of, stale_layout, update_nodes, validate, validation_marks},
    popup_sight::is_anchored,
    reveal::{
        CLAMP_ROUNDS, END_ROUNDS, PLACE_ROUNDS, REVEAL_ROUNDS, Reveal, START_ROUNDS, asked_steps, far_starts,
        kept_ends, next_step, past_the_end, waiting_ranges,
    },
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
/// every scrolling node is: what `ViewCx::viewport`, `ViewCx::size`, `ViewCx::wrap_width` and `ViewCx::content` hand to the view. Only the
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
                width: placed.rect.width + placed.max_scroll.width as f32,
                height: placed.rect.height + placed.max_scroll.height as f32,
            };
            (placed.key.clone(), content)
        });
        contents.collect()
    } else {
        BTreeMap::new()
    };
    let wrap_widths = if reads.wrap_widths {
        let measured = measured.iter().filter_map(|key| layout.get(key));
        let widths = (layout.scrolling().chain(measured)).map(|placed| (placed.key.clone(), placed.exact_width));
        widths.collect()
    } else {
        BTreeMap::new()
    };
    LaidSizes {
        boxes,
        contents,
        wrap_widths,
    }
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
            .chain(self.next_middle_scroll_ms())
            .chain(self.next_crossing_ms())
            .chain(self.next_drag_rest_ms())
            .chain(self.next_press_rest_ms())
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
        self.follow_language();
        self.sync_pictures();
        static REMEMBER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.runtime.sync_view();
        self.follow_loaded_fonts();
        self.updates_pending.then(self.runtime.take_update_costs());
        let views_before = self.runtime.view_us();
        let mut stages = Stages {
            view_us: views_before - self.views_reported_us,
            ..Stages::default()
        };
        let mut clock = StageClock::start();
        let theme = self.runtime.shared_theme();
        let checked = self.is_checked();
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
        let mut place_rounds = 0;
        let mut clamp_rounds = 0;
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
                let stale = clock.skip(|| {
                    let fresh = layout_window_scrolled(root, viewport, &measure, &scroll);
                    stale_layout(&fresh, &layout)
                });
                if let Some(stale) = stale {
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
            let ranges = waiting_ranges(&layout, self.runtime.ui());
            let steps = self.runtime.ui().place_steps(&ranges);
            if place_rounds < PLACE_ROUNDS && !steps.is_empty() {
                place_rounds += 1;
                drop((layout, laid.sources));
                self.runtime.ui_mut().settle_places(&ranges);
                self.rebuild_if_read(steps.iter().map(|(key, _)| key));
                continue;
            }
            let starts = far_starts(&layout, self.runtime.ui());
            let unheld = self.runtime.ui().unheld_far_starts(&starts);
            if start_rounds < START_ROUNDS && !unheld.is_empty() {
                start_rounds += 1;
                drop((layout, laid.sources));
                self.hold_far_starts(&starts);
                self.rebuild_if_read(&unheld);
                continue;
            }
            let ends = kept_ends(&layout, self.runtime.ui());
            let unsettled = self.runtime.ui().unsettled_ends(&ends);
            if end_rounds < END_ROUNDS && !unsettled.is_settled() {
                end_rounds += 1;
                drop((layout, laid.sources));
                self.runtime.ui_mut().settle_ends(&ends);
                if unsettled.told_otherwise {
                    let moved = unsettled.moved.first().cloned();
                    self.runtime.rebuild_for(BuildCause::Scroll, moved);
                } else {
                    self.rebuild_if_read(&unsettled.moved);
                }
                continue;
            }
            match next_step(root, &layout, self.runtime.ui(), self.memory.revealed) {
                Reveal::Scroll(key, offset) if revealed.len() < REVEAL_ROUNDS => {
                    drop((layout, laid.sources));
                    self.ground(&key);
                    self.runtime.ui_mut().scroll.insert(key.clone(), offset);
                    self.rebuild_if_read([&key]);
                    revealed.push((key, offset));
                    continue;
                }
                Reveal::Scroll(..) => self.memory.revealed = self.runtime.ui().focus_moves,
                Reveal::Done(moves) => self.memory.revealed = moves,
                Reveal::Wait => {}
            }
            let to_caret = (self.caret_sight_step(&layout)).filter(|_| revealed.len() < REVEAL_ROUNDS);
            if let Some((key, offset)) = to_caret {
                drop((layout, laid.sources));
                self.ground(&key);
                self.runtime.ui_mut().scroll.insert(key.clone(), offset);
                self.rebuild_if_read([&key]);
                revealed.push((key, offset));
                continue;
            }
            self.memory.caret_watch = None;
            let steps = asked_steps(root, &layout, self.runtime.ui());
            if !steps.is_empty() {
                drop((layout, laid.sources));
                for (key, _) in &steps {
                    self.ground(key);
                }
                let ui = self.runtime.ui_mut();
                ui.reveals.clear();
                ui.scroll.extend(steps.iter().cloned());
                self.rebuild_if_read(steps.iter().map(|(key, _)| key));
                revealed.extend(steps);
                continue;
            }
            // A view placed something by an offset its node cannot have any more, as the header of a table over its rows.
            let mut past = past_the_end(&layout, self.runtime.ui());
            past.retain(|(key, _)| self.runtime.view_reads_scroll_of(key));
            if clamp_rounds < CLAMP_ROUNDS && !past.is_empty() {
                clamp_rounds += 1;
                drop((layout, laid.sources));
                for (key, offset) in &past {
                    self.runtime.ui_mut().settle_scroll(key, *offset);
                }
                self.rebuild_if_read(past.iter().map(|(key, _)| key));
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
                self.runtime.rebuild_for(BuildCause::Keyboard, None);
                continue;
            }
            break (layout, laid.sources, viewports);
        };
        self.views_reported_us = self.runtime.view_us();
        let views_in_rounds = self.views_reported_us - views_before;
        stages.view_us += views_in_rounds;
        let updates_in_rounds = self.runtime.update_costs().total_us;
        stages.layout_us = clock.lap().saturating_sub(views_in_rounds + updates_in_rounds);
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
        update_nodes(&mut self.memory.carets, &sources, marks, is_caret);
        let listening = &mut self.memory.listening_for_view;
        update_nodes(listening, &sources, marks, listens_for_view);
        let seen = seen_nodes(listening, &sources, &layout);
        update_nodes(&mut self.memory.anchored, &sources, marks, is_anchored);
        self.memory.popups.note(&self.memory.anchored, &sources, &layout);
        let validated = validation_marks(&self.memory.unpainted, &layout);
        let mut validation = validate(&mut self.memory.valid, &sources, &layout, validated, checked);
        let stale = || {
            self.memory.carets != nodes_of(&sources, is_caret)
                || self.memory.listening_for_view != nodes_of(&sources, listens_for_view)
                || self.memory.anchored != nodes_of(&sources, is_anchored)
        };
        if checked && clock.skip(stale) {
            let message = "the carets, the nodes told of coming into view or the anchored ones kept from the last frame are not those of \
                           the tree";
            validation.push(Diagnostic::new(Code::StaleMemory, message).hint("report the view that triggers it"));
        }
        drop(sources);
        let fresh = checked.then(|| clock.skip(|| build_scene_inked(root, &layout, &theme, &interaction, &ink)));
        // After the last round the sizes are kept only when that builds no view, or a view whose size depends on
        // what it builds would never settle.
        if !self.runtime.viewports_ask_for_a_view(&viewports) {
            self.runtime.set_viewports(viewports);
        }
        if start_rounds < START_ROUNDS {
            let starts = far_starts(&layout, self.runtime.ui());
            self.hold_far_starts(&starts);
        }
        // Nodes that did not settle in this frame go on with the next one.
        if end_rounds < END_ROUNDS {
            let ends = kept_ends(&layout, self.runtime.ui());
            self.runtime.ui_mut().settle_ends(&ends);
        }
        if place_rounds < PLACE_ROUNDS {
            let ranges = waiting_ranges(&layout, self.runtime.ui());
            self.runtime.ui_mut().settle_places(&ranges);
        }
        for (key, offset) in past_the_end(&layout, self.runtime.ui()) {
            self.runtime.ui_mut().settle_scroll(&key, offset);
        }
        if let Some(fresh) = fresh {
            let same = clock.skip(|| {
                fresh.list == scene.list && fresh.diagnostics == scene.diagnostics && fresh.motions == scene.motions
            });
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
            let of_caret = |key: &NodeKey| carets.iter().any(|(_, caret)| caret == key);
            scene.list.commands.retain(|command| !of_caret(&command.key));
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
                clock.skip(|| {
                    let mut reference = scene.list.scaled(scale);
                    reference.rename_images(rename);
                    reference
                })
            });
            let commands = std::mem::take(&mut scene.list.commands);
            let (scaled, used) = self.memory.scaled.scale(commands, scale, rename, spare);
            scene.list.commands = scaled;
            self.memory.scene.recycle_commands(used);
            if clock.skip(|| reference.is_some_and(|reference| reference != scene.list)) {
                let message = "the list kept at the display's scale differs from the list scaled from scratch";
                scene
                    .diagnostics
                    .push(Diagnostic::new(Code::StaleMemory, message).hint("report the view that triggers it"));
            }
        }
        self.draw_overshoot(&mut scene.list, &layout);
        let now = self.runtime.clock().now_ms();
        let placed = (&layout, self.scale);
        let ui = self.runtime.ui();
        let unseen = |key: &NodeKey| ui.unseen_scroll(key);
        let dropped = self.memory.dropped_list.take();
        let drawn = (self.rendered.as_ref().map(|rendered| &*rendered.list)).or(dropped.as_deref());
        self.animation.1 = (self.animation.0).apply_in(&mut scene.list, &scene.motions, now, placed, &unseen, drawn);
        self.draw_middle_scroll(&mut scene.list, &layout);
        let background = theme.color.get("background").copied().unwrap_or(Color::rgb(0, 0, 0));
        let previous = self.rendered.take();
        self.memory.spare_list = previous.as_ref().map(|previous| Arc::clone(&previous.list));
        let ink = ShapedInk {
            text: &self.text,
            fonts: epoch,
        };
        let changes = previous
            .as_ref()
            .map(|previous| self.differ.diff(&previous.list, &scene.list, &ink));
        let mut diagnostics = Diagnostics::default();
        diagnostics.extend(self.runtime.view_diagnostics().clone());
        diagnostics.extend(validation);
        diagnostics.extend(layout.diagnostics.clone());
        diagnostics.extend(scene.diagnostics);
        let fonts = self.layout_epoch();
        let shown = previous.as_ref().map(|previous| &*previous.list);
        let missing = self.glyphs.missing_glyphs(&scene.list, shown, &self.text, fonts);
        let mut fonts_clock = StageClock::start();
        if !missing.is_empty() && self.load_system_fonts_for_missing() {
            stages.fonts_us = fonts_clock.lap();
            stages.scene_us = clock.lap().saturating_sub(stages.fonts_us);
            self.render_frame()?;
            self.stages.add(stages);
            self.slow.spend(stages, zelazo_app::UpdateCosts::default(), &[]);
            return Ok(());
        }
        diagnostics.extend(missing);
        // Nothing is painted then, and a GPU that draws the list instead cannot report what it lacks.
        self.media.note(&scene.list, shown);
        if self.raster == Raster::OnDemand {
            diagnostics.extend(self.media.missing(&scene.list, &self.assets));
        }
        diagnostics.extend(crate::masks::untinted(
            (&scene.list, self.media.places()),
            (self.runtime.node(), &layout),
            &self.assets,
        ));
        let kept_commands = shown.map_or(0, |shown| {
            let pairs = shown.commands.iter().zip(&scene.list.commands);
            pairs.filter(|(before, after)| Arc::ptr_eq(before, after)).count()
        });
        let had_previous = previous.is_some();
        let reusable =
            previous.filter(|previous| previous.background == background && previous.size == (self.width, self.height));
        // A new background or size repaints pixels no command covers, which the diff of the commands cannot see.
        let damage = if had_previous && reusable.is_none() {
            (DamageKind::Full, Vec::new())
        } else {
            damage_kind(changes.as_ref())
        };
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
        self.updates_pending.then(self.runtime.take_update_costs());
        let updates = std::mem::take(&mut self.updates_pending);
        stages.update_us = updates.total_us;
        self.stages = stages;
        let mut stats = frame_stats(&layout, &damage, &draw_stats, (self.width, self.height));
        stats.views = self.runtime.take_view_builds();
        self.slow.spend(stages, updates, &stats.views);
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
        self.note_damage(damage);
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
        self.runtime.check_view_repeats();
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
                self.memory.changed_after = true;
            }
        }
        self.memory.seen = seen;
        Ok(())
    }
}
