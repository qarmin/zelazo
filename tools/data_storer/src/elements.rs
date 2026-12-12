//! What a screen is made of, sent next to its image as `<screen>.elements.json`, and what changed between two of them
//! in words.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde::Deserialize;

pub const ELEMENTS_SUFFIX: &str = ".elements.json";
const ELEMENTS_FORMAT: u32 = 1;
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_CHANGES: usize = 30;
const MAX_LISTED: usize = 5;
const MAX_MOVED_NAMED: usize = 3;
const MAX_TEXT_CHARS: usize = 60;
const MAX_SENTENCE_CHARS: usize = 400;
/// Rects closer than this are the same place: senders print floats.
const SAME_PLACE: f64 = 0.5;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ElementsFile {
    format: u32,
    elements: Vec<Element>,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub id: String,
    pub kind: Option<String>,
    pub text: Option<String>,
    /// x, y, width, height in pixels of the image.
    pub rect: Option<[f64; 4]>,
    #[serde(default)]
    pub attrs: BTreeMap<String, String>,
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Element>, String> {
    let file: ElementsFile = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    if file.format != ELEMENTS_FORMAT {
        return Err(format!(
            "format {} is not known, expected {ELEMENTS_FORMAT}",
            file.format
        ));
    }
    let mut seen = BTreeSet::new();
    if let Some(twice) = file.elements.iter().find(|element| !seen.insert(&element.id)) {
        return Err(format!("two elements share the id {:?}", twice.id));
    }
    Ok(file.elements)
}

/// The elements file of the screen `key` in a snapshot's files; `None` when the snapshot has none for it.
fn read(files_dir: &Path, key: &str) -> Option<Result<Vec<Element>, String>> {
    let path = files_dir.join(format!("{key}{ELEMENTS_SUFFIX}"));
    let size = fs::metadata(&path).ok()?.len();
    if size > MAX_FILE_BYTES {
        return Some(Err(format!("larger than {MAX_FILE_BYTES} bytes")));
    }
    Some(
        fs::read(&path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| parse(&bytes)),
    )
}

/// What changed in the screen `key` between two snapshots, when both describe it.
pub fn changes_of(before_dir: &Path, after_dir: &Path, key: &str) -> Vec<String> {
    match (read(before_dir, key), read(after_dir, key)) {
        (Some(Ok(before)), Some(Ok(after))) => changes(&before, &after),
        (Some(Err(error)), _) | (_, Some(Err(error))) => vec![format!("the elements file is not valid: {error}")],
        _ => Vec::new(),
    }
}

fn shortened(text: &str) -> String {
    if text.chars().count() <= MAX_TEXT_CHARS {
        return text.to_owned();
    }
    let head: String = text.chars().take(MAX_TEXT_CHARS).collect();
    format!("{head}...")
}

fn described(element: &Element) -> String {
    let mut out = String::new();
    if let Some(kind) = &element.kind {
        let _ = write!(out, "{kind} ");
    }
    if let Some(text) = element.text.as_deref().filter(|text| !text.is_empty()) {
        let _ = write!(out, "{:?} ", shortened(text));
    }
    let _ = write!(out, "({})", element.id);
    out
}

fn number(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

fn signed(value: f64) -> String {
    if value > 0.0 {
        format!("+{}", number(value))
    } else {
        number(value)
    }
}

/// Elements that came or went: each by name up to `MAX_LISTED`, the rest counted.
fn listed(elements: &[&Element], verb: &str, out: &mut Vec<String>) {
    for element in elements.iter().take(MAX_LISTED) {
        out.push(format!("{} {verb}", described(element)));
    }
    if elements.len() > MAX_LISTED {
        out.push(format!("{} more elements {verb}", elements.len() - MAX_LISTED));
    }
}

fn changes_of_one(before: &Element, after: &Element, out: &mut Vec<String>) {
    let id = &after.id;
    if before.kind != after.kind {
        out.push(format!(
            "{id} changed kind: {} -> {}",
            before.kind.as_deref().unwrap_or("none"),
            after.kind.as_deref().unwrap_or("none")
        ));
    }
    if before.text != after.text {
        out.push(format!(
            "{id} changed text: {:?} -> {:?}",
            shortened(before.text.as_deref().unwrap_or_default()),
            shortened(after.text.as_deref().unwrap_or_default())
        ));
    }
    if let (Some(a), Some(b)) = (before.rect, after.rect)
        && ((b[2] - a[2]).abs() >= SAME_PLACE || (b[3] - a[3]).abs() >= SAME_PLACE)
    {
        out.push(format!(
            "{} resized from {}x{} to {}x{}",
            described(after),
            number(a[2]),
            number(a[3]),
            number(b[2]),
            number(b[3])
        ));
    }
    let names: BTreeSet<&String> = before.attrs.keys().chain(after.attrs.keys()).collect();
    for name in names {
        let (old, new) = (before.attrs.get(name), after.attrs.get(name));
        if old != new {
            let shown = |value: Option<&String>| {
                value.map_or_else(|| "none".to_owned(), |value| format!("{:?}", shortened(value)))
            };
            out.push(format!("{id} changed {name}: {} -> {}", shown(old), shown(new)));
        }
    }
}

/// Elements that moved, those that moved the same way in one sentence: a row added above moves everything under it.
fn moves(old: &BTreeMap<&str, &Element>, after: &[Element], out: &mut Vec<String>) {
    let mut groups: Vec<((String, String), Vec<&Element>)> = Vec::new();
    for element in after {
        let (Some(a), Some(b)) = (
            old.get(element.id.as_str()).and_then(|earlier| earlier.rect),
            element.rect,
        ) else {
            continue;
        };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        if dx.abs() < SAME_PLACE && dy.abs() < SAME_PLACE {
            continue;
        }
        let by = (signed(dx), signed(dy));
        match groups.iter_mut().find(|(known, _)| *known == by) {
            Some((_, members)) => members.push(element),
            None => groups.push((by, vec![element])),
        }
    }
    for ((dx, dy), members) in groups {
        let names: Vec<String> = members
            .iter()
            .take(MAX_MOVED_NAMED)
            .map(|element| described(element))
            .collect();
        let names = names.join(", ");
        out.push(match members.len() {
            1 => format!("{names} moved by ({dx}, {dy}) px"),
            count if count <= MAX_MOVED_NAMED => format!("{count} elements moved by ({dx}, {dy}) px: {names}"),
            count => format!(
                "{count} elements moved by ({dx}, {dy}) px: {names} and {} more",
                count - MAX_MOVED_NAMED
            ),
        });
    }
}

/// What differs between two descriptions of one screen, one sentence per change, the first `MAX_CHANGES` of them.
pub fn changes(before: &[Element], after: &[Element]) -> Vec<String> {
    let old: BTreeMap<&str, &Element> = before.iter().map(|element| (element.id.as_str(), element)).collect();
    let new: BTreeMap<&str, &Element> = after.iter().map(|element| (element.id.as_str(), element)).collect();
    let mut out = Vec::new();
    let gone: Vec<&Element> = before
        .iter()
        .filter(|element| !new.contains_key(element.id.as_str()))
        .collect();
    let came: Vec<&Element> = after
        .iter()
        .filter(|element| !old.contains_key(element.id.as_str()))
        .collect();
    listed(&gone, "disappeared", &mut out);
    listed(&came, "appeared", &mut out);
    moves(&old, after, &mut out);
    for element in after {
        if let Some(earlier) = old.get(element.id.as_str()) {
            changes_of_one(earlier, element, &mut out);
        }
    }
    for sentence in &mut out {
        if sentence.chars().count() > MAX_SENTENCE_CHARS {
            *sentence = sentence.chars().take(MAX_SENTENCE_CHARS).collect();
        }
    }
    if out.len() > MAX_CHANGES {
        let more = out.len() - MAX_CHANGES;
        out.truncate(MAX_CHANGES);
        out.push(format!("{more} more changes"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elements(json: &str) -> Vec<Element> {
        parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn a_moved_a_renamed_and_a_missing_element_are_told_in_words() {
        let before = elements(
            r#"{"format": 1, "elements": [
                {"id": "save", "kind": "button", "text": "Save", "rect": [10, 20, 100, 40], "attrs": {"disabled": "true"}},
                {"id": "title", "kind": "label", "text": "Settings", "rect": [0, 0, 200, 30]},
                {"id": "old", "text": "Old"}
            ]}"#,
        );
        let after = elements(
            r#"{"format": 1, "elements": [
                {"id": "save", "kind": "button", "text": "Store", "rect": [12, 20, 100, 44]},
                {"id": "title", "kind": "label", "text": "Settings", "rect": [0, 0.2, 200, 30]},
                {"id": "new", "kind": "switch"}
            ]}"#,
        );
        assert_eq!(
            changes(&before, &after),
            [
                r#""Old" (old) disappeared"#,
                "switch (new) appeared",
                r#"button "Store" (save) moved by (+2, 0) px"#,
                r#"save changed text: "Save" -> "Store""#,
                r#"button "Store" (save) resized from 100x40 to 100x44"#,
                r#"save changed disabled: "true" -> none"#,
            ]
        );
        assert!(changes(&before, &before).is_empty());
    }

    #[test]
    fn elements_that_moved_the_same_way_are_one_sentence() {
        let at = |y: f64| -> Vec<Element> {
            (0..5)
                .map(|index| Element {
                    id: format!("row-{index}"),
                    kind: Some("row".to_owned()),
                    text: None,
                    rect: Some([0.0, y + f64::from(index) * 20.0, 100.0, 20.0]),
                    attrs: BTreeMap::new(),
                })
                .collect()
        };
        assert_eq!(
            changes(&at(0.0), &at(40.0)),
            ["5 elements moved by (0, +40) px: row (row-0), row (row-1), row (row-2) and 2 more"]
        );
    }

    #[test]
    fn many_new_elements_are_counted_and_a_long_list_is_cut() {
        let many: Vec<Element> = (0..50)
            .map(|index| Element {
                id: format!("row-{index}"),
                kind: None,
                text: Some(format!("{index}")),
                rect: None,
                attrs: BTreeMap::new(),
            })
            .collect();
        let came = changes(&[], &many);
        assert_eq!(came.len(), 6);
        assert_eq!(came[5], "45 more elements appeared");
        let renamed: Vec<Element> = (0..50)
            .map(|index| Element {
                id: format!("row-{index}"),
                kind: None,
                text: Some(format!("x{index}")),
                rect: None,
                attrs: BTreeMap::new(),
            })
            .collect();
        let all = changes(&many, &renamed);
        assert_eq!(all.len(), MAX_CHANGES + 1);
        assert_eq!(all[MAX_CHANGES], "20 more changes");
    }

    #[test]
    fn an_unknown_format_field_or_a_repeated_id_is_refused() {
        parse(br#"{"format": 2, "elements": []}"#).unwrap_err();
        parse(br#"{"format": 1, "elements": [], "extra": 1}"#).unwrap_err();
        parse(br#"{"format": 1, "elements": [{"id": "a"}, {"id": "a"}]}"#).unwrap_err();
    }
}
