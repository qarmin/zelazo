use std::collections::{BTreeMap, BTreeSet};

use super::{
    AppError, Counts, DiffView, INFO_ICON, ItemV1, MIN_CLUSTER_PIXELS, Html, Outcome, Results, SCRIPT,
    STYLE, SpecV1, Stats, VIEW_ICON, Words, bad, changed_card, failed_card, html, pager, percent, resized_card,
    tag_style, tile,
};

pub fn render(spec: &SpecV1, results: &[u8]) -> Result<Html, AppError> {
    let results: Results =
        serde_json::from_slice(results).map_err(|error| bad(format!("stored comparison results: {error}")))?;
    if results.outcomes.len() != spec.items.len() {
        return Err(bad("stored comparison results do not match the items".to_owned()));
    }
    let entries: Vec<(&ItemV1, &Outcome)> = spec.items.iter().zip(&results.outcomes).collect();
    let words = Words::of(spec);
    let stats = Stats::of(&entries, spec.default_view);
    let raw = Stats::of(&entries, DiffView::Raw);
    let compensated = Stats::of(&entries, DiffView::Compensated);
    let mut changed: Vec<_> = entries
        .iter()
        .filter_map(|(item, outcome)| match outcome {
            Outcome::Changed(difference) => Some((*item, difference)),
            _ => None,
        })
        .collect();
    changed.sort_by(|(_, a), (_, b)| b.share.total_cmp(&a.share));
    let of_status = |status: &str| -> Vec<(&ItemV1, &Outcome)> {
        entries
            .iter()
            .filter(|(_, outcome)| outcome.status() == status)
            .copied()
            .collect()
    };
    Ok(html! {
        style { (Html::from_already_escaped_const(STYLE)) }
        div class="cmp-root" data-view=(spec.default_view.name()) {
        div class="cmp-head" {
            h1 {
                (spec.before_label)
                span class="arrow" { @if words.peers() { " vs " } @else { " -> " } }
                (spec.after_label)
            }
            div class="view-raw" { (summary_line(&raw, &words)) }
            div class="view-compensated" { (summary_line(&compensated, &words)) }
            (details(spec, &raw, &compensated, &words))
        }
        (toolbar(spec, &stats, &raw, &compensated, &words))
        @if !changed.is_empty() {
            section data-section {
                h2 { @if words.peers() { "Different" } @else { "Changed" } }
                div class="cards" data-sortable { @for (item, difference) in &changed { (changed_card(spec, item, difference)) } }
            }
        }
        @for (status, title) in [("resized", if words.peers() { "Different size" } else { "Resized" }), ("failed", "Failed")] {
            @let items = of_status(status);
            @if !items.is_empty() {
                section data-section {
                    h2 { (title) }
                    div class="cards" data-sortable {
                        @for (item, outcome) in &items {
                            @match outcome {
                                Outcome::Resized { .. } => (resized_card(spec, item, outcome, &words)),
                                _ => (failed_card(item, &words)),
                            }
                        }
                    }
                }
            }
        }
        @for (status, title, label) in [
            ("added", "Added", &spec.after_label),
            ("removed", "Removed", &spec.before_label),
            ("identical", "Identical", &spec.after_label),
        ] {
            @let items = of_status(status);
            @if !items.is_empty() {
                section data-section {
                    @if words.peers() && status != "identical" {
                        h2 { "Only in " (label) }
                    } @else {
                        h2 { (title) span class="muted" { " - " (label) } }
                    }
                    div class="cards" data-sortable { @for (item, outcome) in &items { (tile(item, outcome, &words)) } }
                }
            }
        }
        p class="empty-page hidden" { "Nothing matches the filters." }
        div class="bottom-pager" { (pager()) }
        }
        script { (Html::from_already_escaped_const(SCRIPT)) }
    })
}

pub(super) fn summary_line(stats: &Stats<'_>, words: &Words<'_>) -> Html {
    let counts = &stats.counts;
    let changed = if words.peers() {
        counts.changed + counts.resized
    } else {
        counts.changed
    };
    html! {
        p class="summary-line" {
            span class="stat changed" { b { (changed) } " " (words.changed()) }
            @if counts.similar > 0 {
                span class="stat similar" title="differences the compensation removes: antialiasing, sub-pixel shifts, lines 1px thicker" {
                    b { (counts.similar) } " similar"
                }
            }
            @if words.peers() {
                @if counts.added > 0 { span class="stat added" { b { (counts.added) } " " (words.status("added")) } }
                @if counts.removed > 0 { span class="stat removed" { b { (counts.removed) } " " (words.status("removed")) } }
            } @else {
                @if counts.resized > 0 { span class="stat resized" { b { (counts.resized) } " resized" } }
                span class="stat added" { b { (counts.added) } " added" }
                span class="stat removed" { b { (counts.removed) } " removed" }
            }
            @if counts.failed > 0 { span class="stat failed" { b { (counts.failed) } " failed" } }
            span class="stat" { b { (counts.identical) } " identical" }
            span class="stat" { "of " b { (counts.total) } }
            @if let Some(max) = counts.max_share {
                span class="stat" title=(format!("share of differing pixels in the {} image", words.most_changed())) {
                    "largest " (words.change()) " " b { (percent(max)) }
                }
            }
        }
    }
}

pub(super) fn details(spec: &SpecV1, raw: &Stats<'_>, compensated: &Stats<'_>, words: &Words<'_>) -> Html {
    html! {
        details class="menu details-menu" {
            summary class="menu-button" title="what was compared, totals, links" { (Html::from_already_escaped_const(INFO_ICON)) "Details" }
            div class="menu-panel details-panel" {
            dl {
                @for property in &spec.properties {
                    dt { (property.name) }
                    dd { @match &property.href { Some(href) => a href=(href) { (property.value) }, None => (property.value) } }
                }
                @for (class, stats) in [("view-raw", raw), ("view-compensated", compensated)] {
                    @if let Some(mean) = stats.mean_share {
                        dt class=(class) { "mean " (words.change()) }
                        dd class=(class) { (percent(mean)) " of the " (words.changed()) " images' pixels" }
                    }
                    @if stats.changed_pixels > 0 { dt class=(class) { (words.changed()) " pixels" } dd class=(class) { (stats.changed_pixels) } }
                    @if let Some((name, share)) = stats.biggest {
                        dt class=(class) { "biggest " (words.change()) } dd class=(class) { (name) " (" (percent(share)) ")" }
                    }
                }
                dt { "tolerance" } dd { "a pixel differs when a channel differs by more than " (spec.tolerance) " of 255" }
                dt { "compensated" } dd {
                    "a changed pixel is left out when its color lies within the colors around it in the other image (3x3, "
                    "both ways): antialiasing, sub-pixel shifts and lines 1px thicker; groups under "
                    (MIN_CLUSTER_PIXELS) " pixels left over are dropped"
                }
            }
            @if !spec.links.is_empty() {
                p class="links" { @for link in &spec.links { a href=(link.href) { (link.label) } } }
            }
            p class="links" { a href="?files" { "Browse the uploaded files" } }
            }
        }
    }
}

pub(super) fn group_tint(counts: &Counts) -> &'static str {
    if counts.failed > 0 {
        "failed"
    } else if counts.changed + counts.resized > 0 {
        "changed"
    } else if counts.removed > 0 {
        "removed"
    } else if counts.added > 0 {
        "added"
    } else {
        "identical"
    }
}

pub(super) fn group_menu(stats: &Stats<'_>, words: &Words<'_>) -> Html {
    html! {
        details class="menu" id="groups" {
            summary class="chip" { "Groups: " span id="groups-label" { "all" } }
            div class="menu-panel groups-panel" {
                div class="menu-actions" {
                    button class="chip" data-groups="all" { "All" }
                    button class="chip" data-groups="none" { "None" }
                    button class="chip" data-groups="changed" { @if words.peers() { "With differences" } @else { "With changes" } }
                }
                div class="group-list" {
                    @for (group, counts) in &stats.groups {
                        @let changed = counts.changed + counts.resized;
                        label class=(format!("group-row {}", group_tint(counts))) {
                            input type="checkbox" checked data-group-check=(group) data-changes=(changed + counts.added + counts.removed + counts.failed);
                            span class="group-name" { (group) }
                            span class="counter" { (counts.total) }
                            @if words.peers() {
                                @if changed > 0 { span class="counter changed" title="different" { "~" (changed) } }
                                @if counts.added > 0 { span class="counter added" title=(words.status("added")) { (words.after) ":" (counts.added) } }
                                @if counts.removed > 0 {
                                    span class="counter removed" title=(words.status("removed")) { (words.before) ":" (counts.removed) }
                                }
                            } @else {
                                @if changed > 0 { span class="counter changed" { "~" (changed) } }
                                @if counts.added > 0 { span class="counter added" { "+" (counts.added) } }
                                @if counts.removed > 0 { span class="counter removed" { "-" (counts.removed) } }
                            }
                            @if counts.failed > 0 { span class="counter failed" { "!" (counts.failed) } }
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn toolbar(
    spec: &SpecV1,
    stats: &Stats<'_>,
    raw: &Stats<'_>,
    compensated: &Stats<'_>,
    words: &Words<'_>,
) -> Html {
    let counts = &stats.counts;
    let resized = if words.peers() { 0 } else { counts.resized };
    let statuses = [
        ("resized", resized, true),
        ("added", counts.added, true),
        ("removed", counts.removed, true),
        ("failed", counts.failed, true),
        ("identical", counts.identical, false),
    ];
    let mut tags: Vec<&str> = spec
        .items
        .iter()
        .flat_map(|item| item.tags.iter().map(String::as_str))
        .collect();
    tags.sort_unstable();
    tags.dedup();
    let mut filters: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (key, value) in spec.items.iter().flat_map(|item| &item.filters) {
        filters.entry(key).or_default().insert(value);
    }
    let moving = spec.items.iter().filter(|item| !item.motion.is_empty()).count();
    html! {
        div class="cmp-toolbar" {
            div class="segmented" title="the raw difference, or what is left without antialiasing, sub-pixel shifts and 1px thicker lines" {
                button data-view-choice="compensated" { "Compensated" }
                button data-view-choice="raw" { "Raw" }
            }
            div class="segmented" {
                @for (number, (mode, label)) in [("blink", "Blink"), ("side", "Side by side"), ("swipe", "Swipe"), ("highlight", "Highlight")].iter().enumerate() {
                    button data-mode-choice=(mode) title=(format!("key {}", number + 1)) { (label) }
                }
            }
            label class="mode-option" data-for="blink" title=(if words.peers() { "how long each side stays" } else { "how long each version stays" }) {
                "every " output id="blink-label" { "0.7 s" }
                input id="blink-speed" type="range" min="200" max="2000" step="100" value="700";
            }
            label class="mode-option" data-for="swipe"
                title=(format!("where the line between the {} is (also follows the mouse)", if words.peers() { "sides" } else { "versions" })) {
                "split" input id="swipe-split" type="range" min="0" max="100" value="50";
            }
            label class="mode-option" data-for="onion" title=(if words.peers() {
                format!("how much of {} shows over {}", words.after, words.before)
            } else {
                "how much of the new version shows over the old one".to_owned()
            }) {
                "opacity" input id="onion-opacity" type="range" min="0" max="100" value="50";
            }
            div class="filters" {
                @let merged = if words.peers() { counts.resized } else { 0 };
                @let changed = (raw.counts.changed + merged, compensated.counts.changed + merged);
                @if changed.0 + changed.1 > 0 {
                    button class="chip toggle status changed on" data-status-toggle="changed" title=(format!("show or hide {}", words.images("changed"))) {
                        (words.changed()) " " span class="counter view-raw" { (changed.0) } span class="counter view-compensated" { (changed.1) }
                    }
                }
                @if compensated.counts.similar > 0 {
                    button class="chip toggle status similar view-compensated" data-status-toggle="similar"
                        title="show or hide the images whose difference the compensation removes" {
                        "similar " span class="counter" { (compensated.counts.similar) }
                    }
                }
                @for (status, count, on) in statuses {
                    @if count > 0 {
                        button class=(format!("chip toggle status {status}{}", if on { " on" } else { "" })) data-status-toggle=(status)
                            title=(format!("show or hide {}", words.images(status))) {
                            (words.status(status)) " " span class="counter" { (count) }
                        }
                    }
                }
                @if moving > 0 {
                    button class="chip toggle status motion on" data-motion-toggle
                        title="show the images whose animations changed, whatever their pixels" {
                        "motion changed " span class="counter" { (moving) }
                    }
                }
                @for tag in &tags {
                    button class="chip toggle tag on" style=(tag_style(tag)) data-tag-toggle=(tag) title=(format!("show or hide the images tagged {tag}")) { (tag) }
                }
                @for (key, values) in &filters {
                    label class="filter-select" title=(format!("show only the images with this {key}")) {
                        (key) " "
                        select data-filter-key=(key) {
                            option value="" { "all" }
                            @for value in values { option value=(value) { (value) } }
                        }
                    }
                }
                @if !stats.groups.is_empty() { (group_menu(stats, words)) }
                input id="search" type="search" placeholder="filter by name";
            }
            div class="toolbar-end" {
                (pager())
                details class="menu" {
                    summary class="menu-button" title="image size, images per page, order, more modes, advanced stats" { (Html::from_already_escaped_const(VIEW_ICON)) "View" }
                    div class="menu-panel view-panel" {
                        div class="option" {
                            span { "More modes" }
                            div class="segmented small" {
                                button data-mode-choice="onion" title="key 5" { "Onion skin" }
                                button data-mode-choice="diff" title="key 6" { "Diff only" }
                            }
                        }
                        div class="option" {
                            span { "Image size" }
                            div class="segmented small" { @for size in ["S", "M", "L", "XL"] { button data-size-choice=(size) { (size) } } }
                        }
                        label class="option" {
                            span { "Per page" }
                            select id="page-size" {
                                @for size in ["10", "25", "50"] { option value=(size) { (size) } }
                                option value="0" { "all" }
                            }
                        }
                        label class="option" {
                            span { "Order" }
                            select id="sort" {
                                option value="change" { (words.most_changed()) " first" }
                                option value="name" { "by name" }
                                option value="group" { "by group" }
                            }
                        }
                        label class="option" {
                            span { "Advanced stats" }
                            input id="advanced" type="checkbox";
                        }
                        label class="option" title="outline the changed regions in highlight and diff only" {
                            span { "Region boxes" }
                            input id="boxes" type="checkbox";
                        }
                    }
                }
            }
        }
    }
}
