//! The part of a project page that lists snapshots (releases and commits, with filters) and comparisons.
use std::collections::{BTreeMap, BTreeSet};

use maud::{Html, html};
use percent_encoding::utf8_percent_encode;

use crate::{
    api::{PROP_PREFIX, SnapshotFilter},
    comparison::ComparisonMeta,
    pages::{PATH_SEGMENT, PageQuery, count, tag_style, time_tag},
    size::format_size,
    snapshot::{DEFAULT_IMPLEMENTATION, SnapshotMeta, Source, short_rev},
    templates::{Headline, image_comparison::Comparison},
};

const STAR_ICON: &str = r#"<svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor" aria-hidden="true"><path d="M12 2.5l2.9 6 6.6.9-4.8 4.6 1.2 6.5L12 17.4 6.1 20.5l1.2-6.5L2.5 9.4l6.6-.9z"/></svg>"#;
const ARROW_ICON: &str = r#"<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12h16M14 6l6 6-6 6"/></svg>"#;
/// A path below a comparison's files: every part encoded as a path segment, the slashes kept.
const PICTURE_PATH: &percent_encoding::AsciiSet = &PATH_SEGMENT.remove(b'/');
const MAX_ROWS: usize = 200;
const MAX_COMPARISONS: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Releases,
    Commits,
}

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Releases => "releases",
            Self::Commits => "commits",
        }
    }

    fn holds(self, snapshot: &SnapshotMeta) -> bool {
        snapshot.tag.is_some() == (self == Self::Releases)
    }
}

fn filled(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|value| !value.is_empty())
}

fn source_named(name: &str) -> Option<Source> {
    [(Source::Ci, "ci"), (Source::Manual, "manual"), (Source::Agent, "agent")]
        .into_iter()
        .find_map(|(source, text)| (text == name).then_some(source))
}

fn filter_of(query: &PageQuery) -> SnapshotFilter {
    SnapshotFilter {
        rev: None,
        tag: None,
        branch: filled(&query.branch).map(str::to_owned),
        implementation: filled(&query.implementation).map(str::to_owned),
        author: filled(&query.author).map(str::to_owned),
        source: filled(&query.source).and_then(source_named),
        min_screens: filled(&query.min_screens).and_then(|text| text.parse().ok()),
        property: filled(&query.property).map(str::to_owned),
        props: query.props.clone(),
        q: filled(&query.q).map(str::to_owned),
    }
}

fn tab_link(query: &PageQuery, tab: Tab) -> String {
    let mut parts = vec![format!("tab={}", tab.name())];
    for (name, value) in [
        ("q", &query.q),
        ("author", &query.author),
        ("source", &query.source),
        ("implementation", &query.implementation),
        ("branch", &query.branch),
        ("min_screens", &query.min_screens),
        ("property", &query.property),
        ("group_by", &query.group_by),
    ] {
        if let Some(value) = filled(value) {
            parts.push(format!("{name}={}", utf8_percent_encode(value, PATH_SEGMENT)));
        }
    }
    for (key, value) in &query.props {
        parts.push(format!(
            "{PROP_PREFIX}{}={}",
            utf8_percent_encode(key, PATH_SEGMENT),
            utf8_percent_encode(value, PATH_SEGMENT)
        ));
    }
    format!("?{}", parts.join("&"))
}

fn asks_for_snapshots(query: &PageQuery) -> bool {
    [
        &query.q,
        &query.author,
        &query.source,
        &query.implementation,
        &query.branch,
        &query.min_screens,
        &query.property,
        &query.group_by,
    ]
    .into_iter()
    .any(|value| filled(value).is_some())
        || !query.props.is_empty()
}

pub fn has_content(snapshots: &[SnapshotMeta], comparisons: &[ComparisonMeta]) -> bool {
    !snapshots.is_empty() || !comparisons.is_empty()
}

pub fn sections(
    project: &str,
    snapshots: &[SnapshotMeta],
    comparisons: &[ComparisonMeta],
    query: &PageQuery,
) -> Html {
    let tab = match query.tab.as_deref() {
        Some("releases") => Tab::Releases,
        Some("commits") => Tab::Commits,
        _ if snapshots.iter().any(|snapshot| snapshot.tag.is_some()) => Tab::Releases,
        _ => Tab::Commits,
    };
    let filter = filter_of(query);
    let matching: Vec<&SnapshotMeta> = snapshots.iter().filter(|snapshot| filter.matches(snapshot)).collect();
    let shown: Vec<&SnapshotMeta> = matching
        .iter()
        .copied()
        .filter(|snapshot| tab.holds(snapshot))
        .collect();
    let releases = matching.iter().filter(|snapshot| Tab::Releases.holds(snapshot)).count();
    let commits = matching.len() - releases;
    let mut shown = shown;
    if let Some(key) = filled(&query.group_by) {
        shown.sort_by_key(|snapshot| snapshot.properties.get(key).cloned().unwrap_or_default());
    }
    let rows = grouped_rows(&shown, filled(&query.group_by));
    let mut ordered: Vec<&ComparisonMeta> = comparisons.iter().filter(|comparison| comparison.favourite).collect();
    ordered.extend(comparisons.iter().filter(|comparison| !comparison.favourite));
    let picking = comparisons.is_empty() || query.tab.is_some() || asks_for_snapshots(query);
    html! {
        @if !ordered.is_empty() {
            h2 class="section" { "Comparisons " span class="counter" { (comparisons.len()) } }
            div class="comparisons" {
                @for comparison in ordered.iter().take(MAX_COMPARISONS) { (comparison_tile(project, comparison)) }
            }
            @if ordered.len() > MAX_COMPARISONS {
                p class="muted" { "Showing " (MAX_COMPARISONS) " of " (ordered.len()) "." }
            }
        }
        details class="picker" open[picking] {
            summary {
                span class="picker-title" { "Compare releases or commits" }
                span class="muted" { (count(releases, "release", "releases")) ", " (count(commits, "commit", "commits")) }
            }
            nav class="tabs" {
                a class=(if tab == Tab::Releases { "tab on" } else { "tab" }) href=(tab_link(query, Tab::Releases)) { "Releases " span class="counter" { (releases) } }
                a class=(if tab == Tab::Commits { "tab on" } else { "tab" }) href=(tab_link(query, Tab::Commits)) { "Commits " span class="counter" { (commits) } }
            }
            (filters(project, snapshots, query, tab))
            @if shown.is_empty() {
                div class="empty" { "No " (tab.name()) " match." }
            } @else {
                div class="toolbar" {
                    button class="button primary" data-compare=(format!("/api/projects/{project}/comparisons")) disabled { "Compare the two selected" }
                    span class="muted" data-pick-hint { "Select two snapshots." }
                }
                table class="files snapshots" {
                    tr {
                        th {} th { "Version" } th { "Implementation" } th { "Branch" } th { "By" }
                        th class="num" { "Screens" } th { "Date" } th class="num" { "Size" } th { "Compared" } th {}
                    }
                    @for (header, snapshot) in &rows {
                        @if let Some(header) = header { tr class="group" { th colspan="10" { (header) } } }
                        (snapshot_row(project, snapshot, comparisons))
                    }
                }
                @if shown.len() > MAX_ROWS {
                    p class="muted" { "Showing " (MAX_ROWS) " of " (shown.len()) " - narrow the filter." }
                }
            }
        }
    }
}

/// The rows to show (up to `MAX_ROWS`), each with the heading of its group when it opens one.
fn grouped_rows<'a>(shown: &[&'a SnapshotMeta], group_key: Option<&str>) -> Vec<(Option<String>, &'a SnapshotMeta)> {
    let mut last: Option<&str> = None;
    shown
        .iter()
        .take(MAX_ROWS)
        .map(|snapshot| {
            let header = group_key.and_then(|key| {
                let group = snapshot.properties.get(key).map_or("", String::as_str);
                let opens = last != Some(group);
                last = Some(group);
                opens.then(|| format!("{key} = {group}"))
            });
            (header, *snapshot)
        })
        .collect()
}

fn distinct<'a>(
    snapshots: &'a [SnapshotMeta],
    pick: impl Fn(&'a SnapshotMeta) -> Option<&'a str>,
) -> BTreeSet<&'a str> {
    snapshots.iter().filter_map(pick).collect()
}

fn select(name: &str, label: &str, options: &BTreeSet<&str>, chosen: Option<&str>) -> Html {
    html! {
        @if !options.is_empty() {
            label { (label) " "
                select name=(name) {
                    option value="" { "any" }
                    @for option in options { option value=(option) selected[chosen == Some(*option)] { (option) } }
                }
            }
        }
    }
}

fn filters(project: &str, snapshots: &[SnapshotMeta], query: &PageQuery, tab: Tab) -> Html {
    let authors = distinct(snapshots, |snapshot| snapshot.author.as_deref());
    let branches = distinct(snapshots, |snapshot| snapshot.branch.as_deref());
    let implementations: BTreeSet<&str> = snapshots
        .iter()
        .map(|snapshot| snapshot.implementation.as_str())
        .collect();
    let sources: BTreeSet<&str> = ["ci", "manual", "agent"].into_iter().collect();
    let mut property_values: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (key, value) in snapshots.iter().flat_map(|snapshot| &snapshot.properties) {
        property_values.entry(key).or_default().insert(value);
    }
    html! {
        form class="filters" method="get" action=(format!("/projects/{project}")) {
            input type="hidden" name="tab" value=(tab.name());
            input type="search" name="q" placeholder="version, branch, author" value=(filled(&query.q).unwrap_or_default());
            (select("author", "author", &authors, filled(&query.author)))
            (select("source", "source", &sources, filled(&query.source)))
            @if implementations.len() > 1 { (select("implementation", "implementation", &implementations, filled(&query.implementation))) }
            (select("branch", "branch", &branches, filled(&query.branch)))
            label { "screens at least " input type="number" min="0" name="min_screens" value=(filled(&query.min_screens).unwrap_or_default()); }
            @for (key, values) in &property_values {
                (select(&format!("{PROP_PREFIX}{key}"), key, values, query.props.get(*key).map(String::as_str)))
            }
            @if !property_values.is_empty() {
                label { "group by "
                    select name="group_by" {
                        option value="" { "none" }
                        @for (key, _) in &property_values { option value=(key) selected[filled(&query.group_by) == Some(*key)] { (key) } }
                    }
                }
            }
            input type="text" name="property" placeholder="property key:value" value=(filled(&query.property).unwrap_or_default());
            button class="button" type="submit" { "Filter" }
            a class="button" href=(format!("/projects/{project}?tab={}", tab.name())) { "Clear" }
        }
    }
}

fn snapshot_row(project: &str, snapshot: &SnapshotMeta, comparisons: &[ComparisonMeta]) -> Html {
    let involved: Vec<&ComparisonMeta> = comparisons
        .iter()
        .filter(|comparison| comparison.before == snapshot.id || comparison.after == snapshot.id)
        .collect();
    let message = if involved.is_empty() {
        format!("Delete snapshot {}?", snapshot.id)
    } else {
        format!(
            "Delete snapshot {} and the {} that use it ({})?",
            snapshot.id,
            count(involved.len(), "comparison", "comparisons"),
            involved
                .iter()
                .map(|comparison| comparison.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    html! {
        tr {
            td { input type="checkbox" name="snapshot" value=(snapshot.id) data-pick; }
            td {
                a href=(format!("/p/{project}/snapshot/{}/?files", snapshot.id)) title=(snapshot.rev) { (snapshot.label()) }
                @if snapshot.tag.is_some() { span class="muted" { " " (short_rev(&snapshot.rev)) } }
                @for (key, value) in &snapshot.modes { span class="badge" title=(key) { (value) } " " }
                @if !snapshot.has_commit { span class="badge" title="the sender gave no revision" { "no commit" } }
                @if snapshot.replaced_at.is_some() { span class="badge" title="sent again, replaced the earlier one" { "replaced" } }
            }
            td {
                @if snapshot.implementation != DEFAULT_IMPLEMENTATION {
                    span class="upload-tag tinted" style=(tag_style(&snapshot.implementation)) { (snapshot.implementation) }
                }
            }
            td { (snapshot.branch.as_deref().unwrap_or_default()) }
            td title="declared by the sender, not verified" {
                (snapshot.author.as_deref().unwrap_or_default())
                @if let Some(source) = snapshot.source { span class="muted" { " " (source_text(source)) } }
            }
            td class="num" { (snapshot.screens) }
            td { (time_tag(snapshot.time(), false)) }
            td class="num" { (format_size(snapshot.size_bytes)) }
            td {
                @for comparison in &involved {
                    @let other = if comparison.before == snapshot.id { &comparison.after_label } else { &comparison.before_label };
                    a class="chip" href=(format!("/p/{project}/compare/{}/", comparison.id)) { "vs " (other) }
                    " "
                }
            }
            td { button class="button danger" data-delete=(format!("/api/projects/{project}/snapshots/{}", snapshot.id)) data-confirm=(message) data-after="" { "Delete" } }
        }
    }
}

fn source_text(source: Source) -> &'static str {
    match source {
        Source::Ci => "ci",
        Source::Manual => "manual",
        Source::Agent => "agent",
    }
}

fn comparison_tile(project: &str, comparison: &ComparisonMeta) -> Html {
    let url = format!("/p/{project}/compare/{}/", comparison.id);
    let favourite_url = format!("/api/projects/{project}/comparisons/{}/favourite", comparison.id);
    let kind = match comparison.kind {
        Comparison::Versions => "versions",
        Comparison::Peers => "implementations",
    };
    html! {
        article class=(if comparison.favourite { "comparison favourite" } else { "comparison" }) {
            a class="card-link" href=(url) aria-label=(comparison.title) {}
            div class="cover" {
                @match &comparison.thumbnail {
                    Some(picture) => {
                        @let src = format!("{url}{}", utf8_percent_encode(picture, PICTURE_PATH));
                        img class="backdrop" loading="lazy" alt="" src=(src);
                        img class="picture" loading="lazy" alt="" src=(src);
                    }
                    None => div class="no-picture" { "no picture" },
                }
            }
            div class="tile-top" {
                span class="kind" { (kind) }
                (time_tag(comparison.created_at, false))
                button class=(if comparison.favourite { "star on" } else { "star" }) data-star=(favourite_url) data-on=(comparison.favourite)
                    title=(if comparison.favourite { "remove from favourites" } else { "add to favourites" }) aria-label="favourite" { (Html::from_already_escaped_const(STAR_ICON)) }
            }
            div class="sides" {
                span class="side" { (comparison.before_label) }
                span class="arrow" { (Html::from_already_escaped_const(ARROW_ICON)) }
                span class="side" { (comparison.after_label) }
            }
            @match &comparison.headline {
                Some(headline) => (headline_chips(headline)),
                None => div class="summary" { (comparison.summary) },
            }
            div class="tile-bottom" {
                span class="id" { (comparison.id) }
                button class="button danger small" data-delete=(format!("/api/projects/{project}/comparisons/{}", comparison.id))
                    data-confirm=(format!("Delete comparison {}? The snapshots stay.", comparison.id)) { "Delete" }
            }
        }
    }
}

fn headline_chips(headline: &Headline) -> Html {
    let counts = [
        (headline.changed, "changed", "changed"),
        (headline.resized, "resized", "resized"),
        (headline.added, "added", "added"),
        (headline.removed, "removed", "removed"),
        (headline.failed, "failed", "failed"),
    ];
    let quiet = counts.iter().all(|(number, _, _)| *number == 0);
    html! {
        div class="headline" {
            @if quiet {
                span class="stat same" { "no changes in " (headline.total) }
            } @else {
                @for (number, class, word) in counts {
                    @if number > 0 { span class=(format!("stat {class}")) { b { (number) } " " (word) } }
                }
                span class="stat total" { "of " (headline.total) }
            }
        }
    }
}
