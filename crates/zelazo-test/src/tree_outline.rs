use std::fmt::{self, Write as _};

use serde::Serialize;
use zelazo_ir::{CheckState, EventKind, Extent, Layer, Role, State, Value};

use crate::tree::{ScrollInfo, TreeDump, TreeNode};

/// Longer texts are cut in the outline; the dump has them whole.
const LONGEST_TEXT: usize = 120;
const INDENT: &str = "  ";

impl TreeDump {
    /// The dump as lines to read, a node each, indented by what it lies in: `button "Save" (save) disabled 16,56 71x32`.
    /// Boxes that only arrange others are left out, and so are labels that repeat the name of their button; a cell
    /// that holds one label and nothing else says what the label does.
    pub fn outline(&self) -> Vec<String> {
        let entries = self.entries();
        let mut lines = Vec::with_capacity(entries.len());
        let mut rest = entries.as_slice();
        while let [entry, after @ ..] = rest {
            let label = after.first().filter(|label| is_only_label(entry, label, after.get(1)));
            let line = line_of(entry.node, label.and_then(|label| label.node.text.as_ref()));
            lines.push(format!("{}{line}", INDENT.repeat(entry.depth)));
            rest = after.get(usize::from(label.is_some())..).unwrap_or_default();
        }
        lines
    }

    fn entries(&self) -> Vec<Entry<'_>> {
        // For every node its depth in the outline and the shown node it lies in, itself when it is shown.
        let mut places: Vec<(usize, Option<usize>)> = Vec::with_capacity(self.nodes.len());
        let mut entries = Vec::new();
        for (index, node) in self.nodes.iter().enumerate() {
            let (depth, above) = node
                .parent
                .and_then(|parent| places.get(parent).copied())
                .unwrap_or((0, None));
            if tells_something(node, above.and_then(|above| self.nodes.get(above))) {
                entries.push(Entry { node, depth });
                places.push((depth + 1, Some(index)));
            } else {
                places.push((depth, above));
            }
        }
        entries
    }
}

struct Entry<'a> {
    node: &'a TreeNode,
    depth: usize,
}

/// Whether `label` is all that the item `entry` holds; `next` is what comes after it.
fn is_only_label(entry: &Entry<'_>, label: &Entry<'_>, next: Option<&Entry<'_>>) -> bool {
    let item = matches!(
        entry.node.role,
        Role::Cell | Role::ListItem | Role::ColumnHeader | Role::TreeItem
    );
    let plain = label.node.role == Role::Label
        && label.node.paint.is_none()
        && label.node.diagnostics.is_empty()
        && !label.node.interactive;
    item && plain
        && entry.node.name.is_none()
        && label.depth == entry.depth + 1
        && next.is_none_or(|next| next.depth <= entry.depth)
}

fn tells_something(node: &TreeNode, above: Option<&TreeNode>) -> bool {
    let only_placed = node.role == Role::Group
        && matches!(node.state.extent.as_deref(), Some(Extent::Item(_)))
        && State {
            extent: None,
            ..node.state.clone()
        }
        .is_default();
    let has_state = !node.state.is_default() && !only_placed;
    let flagged = node.focused || has_state || node.scroll.is_some() || !node.diagnostics.is_empty();
    if node.interactive || flagged {
        return true;
    }
    match (&node.name, &node.text) {
        (None, None) => match node.role {
            Role::Group | Role::Label | Role::Caret => false,
            // A drawing of its own (a line of a chart), not the mark or the icon of a control or an item.
            Role::Image => above.is_none_or(|above| matches!(above.role, Role::Group | Role::Image | Role::Canvas)),
            _ => true,
        },
        (None, Some(text)) => !text.is_empty() && above.is_none_or(|above| !repeats(above, text)),
        (Some(_), _) => true,
    }
}

/// Whether `text` only shows what `above` is already said to be called or to hold.
fn repeats(above: &TreeNode, text: &str) -> bool {
    above.name.as_deref() == Some(text) || matches!(&above.state.value, Some(Value::Text(held)) if held == text)
}

fn line_of(node: &TreeNode, inside: Option<&String>) -> String {
    let mut line = node.role.as_str().to_owned();
    let said = node.name.as_ref().or(node.text.as_ref()).or(inside);
    if let Some(said) = said.filter(|said| !said.is_empty()) {
        push(&mut line, Quoted(said));
    }
    push(&mut line, format_args!("({})", node.key));
    if let (Some(_), Some(text)) = (&node.name, &node.text)
        && node.name != node.text
    {
        push(&mut line, format_args!("text {}", Quoted(text)));
    }
    push_state(&mut line, &node.state);
    push_place(&mut line, node);
    line
}

fn push(line: &mut String, word: impl fmt::Display) {
    let _ = write!(line, " {word}");
}

fn push_state(line: &mut String, state: &State) {
    match &state.value {
        Some(Value::Text(text)) => push(line, format_args!("= {}", Quoted(text))),
        Some(Value::Number(number)) => push(line, format_args!("= {}", (number * 1e4).round() / 1e4)),
        _ => {}
    }
    match state.extent.as_deref() {
        Some(Extent::Number(limits)) => {
            let end = |end: Option<f64>| end.map_or_else(String::new, |end| end.to_string());
            push(line, format_args!("in {}..{}", end(limits.min), end(limits.max)));
        }
        Some(Extent::Items { count, .. }) => push(line, format_args!("of {count} items")),
        Some(Extent::Item(at)) => push(line, format_args!("item {at}")),
        Some(Extent::Level(depth)) => push(line, format_args!("level {depth}")),
        Some(Extent::Branch { at, level }) => push(line, format_args!("item {at} level {level}")),
        _ => {}
    }
    match state.checked {
        Some(CheckState::On) => push(line, "checked"),
        Some(CheckState::Off) => push(line, "unchecked"),
        Some(_) => push(line, "partly checked"),
        None => {}
    }
    match state.expanded {
        Some(true) => push(line, "expanded"),
        Some(false) => push(line, "collapsed"),
        None => {}
    }
    let flags = [
        (state.selected, "selected"),
        (state.current, "current"),
        (state.disabled, "disabled"),
        (state.read_only, "read-only"),
        (state.invalid, "invalid"),
        (state.busy, "busy"),
    ];
    push_flags(line, &flags);
}

fn push_place(line: &mut String, node: &TreeNode) {
    let flags = [
        (node.focused, "focused"),
        (node.hovered, "hovered"),
        (node.pressed, "pressed"),
        (node.destructive, "destructive"),
        (!node.visible, "hidden"),
        (!node.on_screen, "off-screen"),
    ];
    push_flags(line, &flags);
    if node.layer != Layer::Base {
        push(line, format_args!("layer {}", name_of(&node.layer)));
    }
    if node.interactive && !matches!(node.listens.as_slice(), [EventKind::Press | EventKind::Change]) {
        let heard: Vec<String> = node.listens.iter().map(name_of).collect();
        push(line, format_args!("hears {}", heard.join(",")));
    }
    if let Some(cover) = &node.covered_by {
        push(line, format_args!("covered by {cover}"));
    }
    if let Some(scroll) = &node.scroll {
        push_scroll(line, scroll);
    }
    if let Some(points) = &node.points {
        push(line, format_args!("{} points", points.len()));
    }
    if let Some(paint) = &node.paint {
        for (what, color) in [("fill", &paint.fill), ("border", &paint.border), ("ink", &paint.ink)] {
            if let Some(color) = color {
                push(line, format_args!("{what} {color}"));
            }
        }
    }
    for code in &node.diagnostics {
        push(line, code);
    }
    let rect = node.rect;
    let [x, y, width, height] = [rect.x, rect.y, rect.width, rect.height].map(short);
    push(line, format_args!("{x},{y} {width}x{height}"));
}

fn push_flags(line: &mut String, flags: &[(bool, &str)]) {
    for (_, flag) in flags.iter().filter(|(set, _)| *set) {
        push(line, flag);
    }
}

fn push_scroll(line: &mut String, scroll: &ScrollInfo) {
    let ways = [
        ("x", scroll.offset_x, scroll.max_x),
        ("y", scroll.offset_y, scroll.max_y),
    ];
    for (axis, offset, most) in ways {
        if most > 0.0 {
            push(
                line,
                format_args!("scrolled {axis} {}/{}", short(offset as f32), short(most)),
            );
        }
    }
}

fn short(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

/// The word the JSON has for a value of an enum.
fn name_of<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

struct Quoted<'a>(&'a str);

impl fmt::Display for Quoted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.char_indices().nth(LONGEST_TEXT) {
            Some((end, _)) => {
                let shown = self.0.get(..end).unwrap_or_default();
                write!(f, "{shown:?}... ({} characters)", self.0.chars().count())
            }
            None => write!(f, "{:?}", self.0),
        }
    }
}
