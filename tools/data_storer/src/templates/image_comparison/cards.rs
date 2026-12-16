use super::{
    Area, DiffView, Difference, ItemV1, Markup, Outcome, SpecV1, Words, delta_percent, href, html, percent, size_text,
    tag_style,
};

pub(super) fn pager() -> Markup {
    html! {
        span class="pager" {
            button class="chip" data-page-step="-1" title="previous page" { "<" }
            span class="page-info" {}
            button class="chip" data-page-step="1" title="next page" { ">" }
        }
    }
}

pub(super) fn item_heading(item: &ItemV1, status: &str, words: &Words<'_>) -> Markup {
    html! {
        h3 {
            span class="item-name" { (item.name) }
            @if let Some(tag) = words.tag(status) { span class=(format!("tag {status}")) { (tag) } }
            @for tag in &item.tags { span class="tag tinted" style=(tag_style(tag)) { (tag) } }
        }
        @if let Some(note) = &item.note { p class="note" { (note) } }
        @if !item.changes.is_empty() {
            ul class="changes" { @for change in &item.changes { li { (change) } } }
        }
        @if !item.motion.is_empty() {
            p class="motion-title" { "Motion" }
            ul class="changes motion" { @for change in &item.motion { li { (change) } } }
            (super::super::curves::curves(&item.motion_curves))
        }
        @if !item.links.is_empty() {
            p class="item-links" { @for link in &item.links { a href=(link.href) { (link.label) } } }
        }
        @if let Some(error) = &item.error { pre class="error" { (error) } }
    }
}

pub(super) struct ItemAttributes {
    pub(super) search: String,
    pub(super) status: &'static str,
    pub(super) tags: String,
    pub(super) filters: String,
    pub(super) group: String,
    pub(super) share: String,
    pub(super) raw: (&'static str, String),
    pub(super) compensated: (&'static str, String),
}

impl ItemAttributes {
    /// The status and share of a changed item, for each view; the others are the same in both.
    pub(super) fn with_views(mut self, spec: &SpecV1, difference: &Difference) -> Self {
        self.status = difference.status_in(spec.default_view);
        self.share = format!("{}", difference.share_in(spec.default_view));
        self.raw = (difference.status_in(DiffView::Raw), format!("{}", difference.share));
        self.compensated = (
            difference.status_in(DiffView::Compensated),
            format!("{}", difference.compensated.share),
        );
        self
    }
}

// Read by the filter, sort and view controls of comparison.js.
pub(super) fn item_attributes(item: &ItemV1, status: &'static str, share: f64) -> ItemAttributes {
    let mut tags: Vec<&str> = item.tags.iter().map(String::as_str).collect();
    if item.error.is_some() && status != "failed" {
        tags.push("failed");
    }
    ItemAttributes {
        search: format!("{} {}", item.name, item.group.as_deref().unwrap_or_default()),
        status,
        tags: tags.join(" "),
        filters: if item.filters.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&item.filters).unwrap_or_default()
        },
        group: item.group.clone().unwrap_or_default(),
        share: format!("{share}"),
        raw: (status, format!("{share}")),
        compensated: (status, format!("{share}")),
    }
}

pub(super) fn card(item: &ItemV1, attributes: &ItemAttributes, class: &str, content: &Markup) -> Markup {
    html! {
        article class=(class) data-name=(attributes.search) data-status=(attributes.status) data-tags=(attributes.tags)
            data-group=(attributes.group) data-share=(attributes.share) data-label=(item.name)
            data-status-raw=(attributes.raw.0) data-share-raw=(attributes.raw.1)
            data-status-compensated=(attributes.compensated.0) data-share-compensated=(attributes.compensated.1)
            data-motion=(if item.motion.is_empty() { "" } else { "changed" })
            data-filters=[(!attributes.filters.is_empty()).then_some(&attributes.filters)] {
            (content)
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "image sizes far below 2^52")]
pub(super) fn changed_card(spec: &SpecV1, item: &ItemV1, difference: &Difference) -> Markup {
    let (before, after) = (item.before.as_deref().map(href), item.after.as_deref().map(href));
    let size = difference.size;
    let image_pixels = (u64::from(size.width) * u64::from(size.height)) as f64;
    let box_style = |area: Area| {
        format!(
            "left:{:.3}%;top:{:.3}%;width:{:.3}%;height:{:.3}%",
            f64::from(area.left) / f64::from(size.width) * 100.0,
            f64::from(area.top) / f64::from(size.height) * 100.0,
            f64::from(area.right - area.left) / f64::from(size.width) * 100.0,
            f64::from(area.bottom - area.top) / f64::from(size.height) * 100.0,
        )
    };
    let area = difference.area;
    let kept = &difference.compensated;
    let attributes = item_attributes(item, "changed", difference.share).with_views(spec, difference);
    card(
        item,
        &attributes,
        "item",
        &html! {
            (item_heading(item, "changed", &Words::of(spec)))
            div class="stats" {
                span class="view-raw" title="share of the image's pixels that differ" { b { (percent(difference.share)) } }
                span class="view-raw" title="number of differing pixels" { (difference.pixels) " px" }
                span class="view-compensated" title="share of the image's pixels that differ after the compensation" {
                    b { (percent(kept.share)) }
                }
                span class="view-compensated" title="differing pixels after the compensation, and before it" {
                    (kept.pixels) " px (raw " (percent(difference.share)) ")"
                }
                span class="advanced" title="largest difference of a single channel" { "max Δ " b { (delta_percent(f64::from(difference.max_delta))) } }
                span class="advanced" title="average largest-channel difference of the differing pixels" { "mean Δ " b { (delta_percent(difference.mean_delta)) } }
                span class="advanced" title="average largest-channel difference over the whole image" { "mean error " b { (delta_percent(difference.mean_error)) } }
                span class="advanced view-raw" title="separate areas of change" { b { (difference.region_count) } @if difference.region_count == 1 { " region" } @else { " regions" } }
                span class="advanced view-compensated" title="separate areas of change after the compensation" { b { (kept.region_count) } @if kept.region_count == 1 { " region" } @else { " regions" } }
                span class="advanced" title="bounding box of all changes" {
                    "area " b { (area.right - area.left) "x" (area.bottom - area.top) } " at " (area.left) "," (area.top)
                    " (" (percent(area.pixels() as f64 / image_pixels)) ")"
                }
                span class="advanced" { (size_text(size)) }
            }
            div class="compare has-stack" {
                figure class="side" { img loading="lazy" alt="" data-src=[&before]; figcaption { (spec.before_label) } }
                figure class="side" { img loading="lazy" alt="" data-src=[&after]; figcaption { (spec.after_label) } }
                div class="stack-box" {
                    div class="stack" data-tolerance=(spec.tolerance) {
                        img class="under" loading="lazy" alt="" data-src=[&before];
                        img class="over" loading="lazy" alt="" data-src=[&after];
                        canvas class="mask" {}
                        @for region in &difference.regions { div class="box view-raw" style=(box_style(*region)) {} }
                        @for region in &kept.regions { div class="box view-compensated" style=(box_style(*region)) {} }
                        div class="handle" {}
                    }
                    div class="stack-caption" data-before=(spec.before_label) data-after=(spec.after_label) {
                        (spec.before_label) " | " (spec.after_label)
                    }
                }
            }
        },
    )
}

pub(super) fn resized_card(spec: &SpecV1, item: &ItemV1, outcome: &Outcome, words: &Words<'_>) -> Markup {
    let (before, after) = (item.before.as_deref().map(href), item.after.as_deref().map(href));
    let attributes = item_attributes(item, words.resized_status(), 1.0);
    card(
        item,
        &attributes,
        "item wide",
        &html! {
            (item_heading(item, "resized", words))
            @if let Outcome::Resized { before: old, after: new } = outcome {
                @if words.peers() {
                    div class="stats" {
                        span { (words.before) " " b { (size_text(*old)) } }
                        span { (words.after) " " b { (size_text(*new)) } }
                    }
                } @else {
                    div class="stats" { span { b { (size_text(*old)) } " -> " b { (size_text(*new)) } } }
                }
            }
            div class="compare" {
                figure class="side" { img loading="lazy" alt="" data-src=[&before]; figcaption { (spec.before_label) } }
                figure class="side" { img loading="lazy" alt="" data-src=[&after]; figcaption { (spec.after_label) } }
            }
        },
    )
}

pub(super) fn failed_card(item: &ItemV1, words: &Words<'_>) -> Markup {
    let attributes = item_attributes(item, "failed", 0.0);
    card(item, &attributes, "item", &item_heading(item, "failed", words))
}

pub(super) fn tile(item: &ItemV1, outcome: &Outcome, words: &Words<'_>) -> Markup {
    let path = item.after.as_deref().or(item.before.as_deref()).map(href);
    let size = match outcome {
        Outcome::Identical(size) | Outcome::Added(size) | Outcome::Removed(size) => Some(*size),
        Outcome::Changed(_) | Outcome::Resized { .. } | Outcome::Failed => None,
    };
    let attributes = item_attributes(item, outcome.status(), 0.0);
    card(
        item,
        &attributes,
        "item tile",
        &html! {
            (item_heading(item, outcome.status(), words))
            @if let Some(size) = size { div class="stats advanced" { (size_text(size)) } }
            img loading="lazy" alt="" data-src=[&path];
        },
    )
}
