//! The sentence and the hint of a slow frame.

use std::fmt::Write as _;

use zelazo_app::{BuildCause, Source, ViewBuild};

use super::{FrameEnd, Painted, SlowFrame, Stage};

const MICROS_PER_MS: f64 = 1000.0;
/// A view with more nodes than this is most often a list built whole.
const MANY_NODES: usize = 2000;

fn ms(micros: u64) -> String {
    format!("{:.1} ms", micros as f64 / MICROS_PER_MS)
}

fn source_name(source: &Source) -> String {
    match source {
        Source::Event { key, event } => format!("{event:?} of `{key}`"),
        Source::Task => "the answer of a task".to_owned(),
        Source::Direct => "sent directly".to_owned(),
        Source::Timer => "a timer".to_owned(),
        Source::Inbox => "a thread's `Inbox`".to_owned(),
    }
}

fn build_name(build: &ViewBuild) -> String {
    let mut name = build.cause.to_string();
    if let Some(key) = &build.key {
        let _ = write!(name, " of `{key}`");
    }
    if build.count > 1 {
        let _ = write!(name, " {} times", build.count);
    }
    name
}

impl SlowFrame {
    /// The same frame with the stage to blame and what is said of it worked out from its numbers.
    pub(super) fn told(mut self) -> Self {
        let costs = self.costs();
        self.work_us = self.stages.total_us() + self.painted.unwrap_or_default().paint_us;
        // Of equals the earliest: the later one may be waiting for it.
        let longest = costs.iter().rev().max_by_key(|(_, us)| *us);
        self.blame = longest.map_or(Stage::Update, |(stage, _)| *stage);
        self.message = self.sentence(&costs);
        self.hint = self.advice().to_owned();
        self
    }

    fn costs(&self) -> [(Stage, u64); 8] {
        let Painted {
            paint_us, present_us, ..
        } = self.painted.unwrap_or_default();
        [
            (Stage::Update, self.stages.update_us),
            (Stage::View, self.stages.view_us),
            (Stage::Layout, self.stages.layout_us),
            (Stage::Scene, self.stages.scene_us),
            (Stage::Fonts, self.stages.fonts_us),
            (Stage::Raster, self.stages.raster_us),
            (Stage::Paint, paint_us),
            (Stage::Present, present_us),
        ]
    }

    fn sentence(&self, costs: &[(Stage, u64)]) -> String {
        let what = match self.end {
            FrameEnd::Shown => "a frame",
            FrameEnd::Unchanged => "a frame that changed nothing on the screen",
            FrameEnd::NoFrame => "messages that brought no frame",
        };
        let blamed_us = costs
            .iter()
            .find(|(stage, _)| *stage == self.blame)
            .map_or(0, |(_, us)| *us);
        let (work, blamed) = (ms(self.work_us), ms(blamed_us));
        let mut text = match self.blame {
            Stage::Present => format!("{what} waited {blamed} for the display after {work} of work"),
            _ => format!("{what} took {work}, {blamed} of it {}", self.detail()),
        };
        let rest: Vec<String> = costs
            .iter()
            .filter(|(stage, us)| *stage != self.blame && ms(*us) != ms(0))
            .map(|(stage, us)| format!("{stage} {}", ms(*us)))
            .collect();
        if !rest.is_empty() {
            let _ = write!(text, " ({})", rest.join(", "));
        }
        if self.end != FrameEnd::NoFrame && !self.causes.reasons.is_empty() {
            let _ = write!(text, "; drawn for {}", self.causes);
        }
        text
    }

    /// What the blamed stage did.
    fn detail(&self) -> String {
        match self.blame {
            Stage::Update => match &self.slowest_update {
                Some(slowest) => {
                    let name = if slowest.message.is_empty() {
                        "a message"
                    } else {
                        &slowest.message
                    };
                    let from = source_name(&slowest.source);
                    if self.updates > 1 {
                        format!(
                            "in `update` for {} messages, {} for the slowest, {name} ({from})",
                            self.updates,
                            ms(slowest.us)
                        )
                    } else {
                        format!("in `update` for {name} ({from})")
                    }
                }
                None => "in `update`".to_owned(),
            },
            Stage::View => {
                let count: u64 = self.views.iter().map(|build| build.count).sum();
                let causes = self.views.iter().map(build_name).collect::<Vec<_>>().join(", ");
                let times = if count > 1 {
                    format!(" {count} times (for {causes})")
                } else {
                    String::new()
                };
                format!("building the view{times} of {}", self.size())
            }
            Stage::Layout => format!(
                "laying out {} and placing {} of {}",
                self.kept.solved_nodes,
                self.kept.placed_nodes,
                self.size()
            ),
            Stage::Scene => format!(
                "making the display list, {} of its {} commands new, from {}",
                self.commands.saturating_sub(self.kept.kept_commands),
                self.commands,
                self.size()
            ),
            Stage::Fonts => "reading the system's fonts for a character the others lack".to_owned(),
            Stage::Raster => format!("painting on the CPU, {} commands", self.commands),
            Stage::Paint => format!(
                "in the window's renderer, {} KiB sent for {} commands",
                self.painted.unwrap_or_default().uploaded_bytes / 1024,
                self.commands
            ),
            Stage::Present => String::new(),
        }
    }

    fn size(&self) -> String {
        match &self.heaviest {
            Some(heaviest) => format!("{} nodes ({} in `{}`)", self.nodes, heaviest.nodes, heaviest.key),
            None => format!("{} nodes", self.nodes),
        }
    }

    fn advice(&self) -> &'static str {
        match self.blame {
            Stage::Update => {
                "the window answers nothing while `update` runs: do the work in Task::run and take its result as a message"
            }
            Stage::View if self.built_again() => {
                "each cause named builds the whole view once more: read ViewCx::size, viewport, scroll and focused only \
                 where the view needs them, and remember the rest with ViewCx::memo"
            }
            _ if self.nodes > MANY_NODES && self.heaviest.is_some() && self.is_built() => {
                "build only the rows in view (virtual_list, virtual_grid)"
            }
            Stage::View => {
                "keep sorted, filtered and formatted data in the state instead of making it in the view, and remember \
                 subtrees that rarely change with ViewCx::memo"
            }
            Stage::Layout => {
                "a node whose size changes moves everything after it: give boxes that change a fixed size; text seen for \
                 the first time is shaped once and is cheap later"
            }
            Stage::Scene => "the more nodes change their look at once, the longer: change only the nodes that need it",
            Stage::Fonts => {
                "happens once: read them when the window opens (WindowOptions::system_fonts_at_start) or bring a font with \
                 those characters (WindowOptions::fonts)"
            }
            Stage::Raster => {
                "the CPU renderer costs by the pixels it repaints: animate smaller areas, avoid large shadows, blurs and \
                 scaled pictures, or draw on the GPU (ZELAZO_RENDERER)"
            }
            Stage::Paint => {
                "new pictures, glyphs and shaders are sent the first time they are drawn: scale large pictures down before \
                 showing them; if it stays slow, compare the renderers with ZELAZO_RENDERER"
            }
            Stage::Present => {
                "the display, the compositor or the graphics driver held the frame, not the application: compare the \
                 renderers with ZELAZO_RENDERER"
            }
        }
    }

    fn built_again(&self) -> bool {
        let again = |build: &ViewBuild| build.cause != BuildCause::State;
        self.views.iter().map(|build| build.count).sum::<u64>() > 1 && self.views.iter().any(again)
    }

    fn is_built(&self) -> bool {
        matches!(self.blame, Stage::View | Stage::Layout | Stage::Scene)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::UpdateCost;
    use zelazo_ir::EventKind;

    use super::{super::Heaviest, *};
    use crate::{FrameCauses, Kept, Reason, Stages};

    fn frame(stages: Stages, painted: Option<Painted>) -> SlowFrame {
        let mut causes = FrameCauses::default();
        causes.add_reason(Reason::Pointer);
        SlowFrame {
            at_ms: 0,
            end: FrameEnd::Shown,
            work_us: 0,
            blame: Stage::Update,
            message: String::new(),
            hint: String::new(),
            stages,
            painted,
            updates: 1,
            slowest_update: Some(UpdateCost {
                message: "Load".to_owned(),
                source: Source::Event {
                    key: "open".into(),
                    event: EventKind::Press,
                },
                us: stages.update_us,
            }),
            views: Vec::new(),
            nodes: 5000,
            commands: 100,
            kept: Kept::default(),
            heaviest: Some(Heaviest {
                key: "files".into(),
                nodes: 4800,
            }),
            causes,
        }
    }

    #[test]
    fn a_slow_update_is_blamed_with_its_message() {
        let stages = Stages {
            update_us: 61_000,
            view_us: 2_000,
            layout_us: 20,
            ..Stages::default()
        };
        let told = frame(stages, None).told();
        assert_eq!((told.blame, told.work_us), (Stage::Update, 63_020));
        assert_eq!(
            told.message,
            "a frame took 63.0 ms, 61.0 ms of it in `update` for Load (Press of `open`) (view 2.0 ms); drawn for pointer"
        );
        assert!(told.hint.contains("Task::run"), "{told}");
    }

    #[test]
    fn a_view_built_for_its_sizes_and_a_view_with_a_whole_list_get_other_advice() {
        let stages = Stages {
            view_us: 30_000,
            ..Stages::default()
        };
        let build = |cause, key: Option<&str>, count| ViewBuild {
            cause,
            key: key.map(Into::into),
            count,
        };
        let mut again = frame(stages, None);
        again.views = vec![
            build(BuildCause::State, None, 1),
            build(BuildCause::Size, Some("list"), 2),
        ];
        let again = again.told();
        assert!(
            again
                .message
                .contains("3 times (for state, size of `list` 2 times) of 5000 nodes (4800 in `files`)"),
            "{again}"
        );
        assert!(again.hint.contains("ViewCx::size"), "{again}");
        let whole = frame(stages, None).told();
        assert!(whole.hint.contains("virtual_list"), "{whole}");
    }

    #[test]
    fn a_wait_for_the_display_is_blamed_only_when_it_is_longer_than_the_work() {
        let stages = Stages {
            view_us: 9_000,
            ..Stages::default()
        };
        let painted = |present_us| {
            Some(Painted {
                paint_us: 1_000,
                present_us,
                uploaded_bytes: 0,
            })
        };
        assert_eq!(frame(stages, painted(8_000)).told().blame, Stage::View);
        let held = frame(stages, painted(900_000)).told();
        assert_eq!(
            (held.blame, held.work_us, held.held_us()),
            (Stage::Present, 10_000, 900_000)
        );
        assert!(
            held.message
                .starts_with("a frame waited 900.0 ms for the display after 10.0 ms of work"),
            "{held}"
        );
    }
}
