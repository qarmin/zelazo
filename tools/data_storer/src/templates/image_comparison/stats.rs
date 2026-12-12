use super::{BTreeMap, DiffView, ItemV1, Outcome, PATH_SEGMENT, Size, Words, utf8_percent_encode};

pub(super) fn thumbnail_path(entries: &[(&ItemV1, &Outcome)]) -> Option<String> {
    let after_of = |wanted: fn(&Outcome) -> bool| {
        entries
            .iter()
            .find(|(_, outcome)| wanted(outcome))
            .and_then(|(item, _)| item.after.clone())
    };
    entries
        .iter()
        .filter_map(|(item, outcome)| match outcome {
            Outcome::Changed(difference) => Some((item, difference.share)),
            _ => None,
        })
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .and_then(|(item, _)| item.after.clone())
        .or_else(|| after_of(|outcome| matches!(outcome, Outcome::Resized { .. })))
        .or_else(|| after_of(|outcome| matches!(outcome, Outcome::Added(_))))
        .or_else(|| {
            entries
                .first()
                .and_then(|(item, _)| item.after.clone().or_else(|| item.before.clone()))
        })
}

#[derive(Default)]
pub(super) struct Counts {
    pub(super) total: usize,
    pub(super) changed: usize,
    pub(super) similar: usize,
    pub(super) resized: usize,
    pub(super) added: usize,
    pub(super) removed: usize,
    pub(super) identical: usize,
    pub(super) failed: usize,
    pub(super) max_share: Option<f64>,
}

impl Counts {
    pub(super) fn add(&mut self, outcome: &Outcome, view: DiffView) {
        self.total += 1;
        match outcome {
            Outcome::Identical(_) => self.identical += 1,
            Outcome::Changed(difference) if difference.status_in(view) == "similar" => self.similar += 1,
            Outcome::Changed(difference) => {
                self.changed += 1;
                let share = difference.share_in(view);
                self.max_share = Some(self.max_share.map_or(share, |max| max.max(share)));
            }
            Outcome::Resized { .. } => self.resized += 1,
            Outcome::Added(_) => self.added += 1,
            Outcome::Removed(_) => self.removed += 1,
            Outcome::Failed => self.failed += 1,
        }
    }
}

pub(super) struct Stats<'a> {
    pub(super) counts: Counts,
    pub(super) mean_share: Option<f64>,
    pub(super) changed_pixels: u64,
    pub(super) biggest: Option<(&'a str, f64)>,
    pub(super) groups: BTreeMap<&'a str, Counts>,
}

impl<'a> Stats<'a> {
    #[expect(clippy::cast_precision_loss, reason = "item counts are small")]
    pub(super) fn of(entries: &[(&'a ItemV1, &'a Outcome)], view: DiffView) -> Self {
        let mut counts = Counts::default();
        let mut groups: BTreeMap<&str, Counts> = BTreeMap::new();
        let mut share_sum = 0.0;
        let mut changed_pixels = 0;
        let mut biggest: Option<(&str, f64)> = None;
        for (item, outcome) in entries {
            counts.add(outcome, view);
            if let Some(group) = &item.group {
                groups.entry(group.as_str()).or_default().add(outcome, view);
            }
            if let Outcome::Changed(difference) = outcome
                && difference.status_in(view) == "changed"
            {
                let share = difference.share_in(view);
                share_sum += share;
                changed_pixels += match view {
                    DiffView::Raw => difference.pixels,
                    DiffView::Compensated => difference.compensated.pixels,
                };
                if biggest.is_none_or(|(_, biggest)| share > biggest) {
                    biggest = Some((item.name.as_str(), share));
                }
            }
        }
        Self {
            mean_share: (counts.changed > 0).then(|| share_sum / counts.changed as f64),
            counts,
            changed_pixels,
            biggest,
            groups,
        }
    }

    pub(super) fn summary(&self, words: &Words<'_>) -> String {
        let counts = &self.counts;
        let changed = if words.peers() {
            counts.changed + counts.resized
        } else {
            counts.changed
        };
        let mut parts = vec![match counts.max_share {
            Some(max) => format!("{changed} {} (max {})", words.changed(), percent(max)),
            None => format!("{changed} {}", words.changed()),
        }];
        if counts.similar > 0 {
            parts.push(format!("{} similar", counts.similar));
        }
        if words.peers() {
            for (status, count) in [("added", counts.added), ("removed", counts.removed)] {
                if count > 0 {
                    parts.push(format!("{count} {}", words.status(status)));
                }
            }
        } else {
            if counts.resized > 0 {
                parts.push(format!("{} resized", counts.resized));
            }
            parts.push(format!("{} added", counts.added));
            parts.push(format!("{} removed", counts.removed));
        }
        if counts.failed > 0 {
            parts.push(format!("{} failed", counts.failed));
        }
        format!("{} of {} images", parts.join(", "), counts.total)
    }
}

pub(super) fn percent(share: f64) -> String {
    let value = share * 100.0;
    if value > 0.0 && value < 0.01 {
        "<0.01%".to_owned()
    } else {
        format!("{value:.2}%")
    }
}

pub(super) fn delta_percent(delta: f64) -> String {
    format!("{:.1}%", delta / 255.0 * 100.0)
}

pub(super) fn href(path: &str) -> String {
    path.split('/')
        .map(|segment| utf8_percent_encode(segment, PATH_SEGMENT).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn size_text(size: Size) -> String {
    format!("{}x{}", size.width, size.height)
}
