//! The nodes of one line: its text, row by row when it wraps, the selection, the caret, the composed text and the
//! line number.

use std::ops::Range;

use zelazo_app::Element;
use zelazo_behavior::line_width;
use zelazo_ir::{
    Dimension, Edges, LayoutStyle, Overflow, Position, Role, Size, Style,
    tokens::{color, typography},
};

use super::{
    CARET_WIDTH, CODE_CHAR_WIDTH, COMPOSITION_LINE, CodeEditor,
    columns::{Columns, expand_tabs, place, row_width},
    selected::Shown,
    wrap::Rows,
};
use crate::{rows::RowBlock, style::token};

/// The line under the segment an input method converts now, thicker than the one under the rest (egui's widths).
const ACTIVE_SEGMENT_LINE: f32 = 2.0;
/// Percent: the marks of found places, faint enough for the text on them in every theme.
const MATCH_OPACITY: u8 = 35;

impl CodeEditor<'_> {
    /// The texts a line shows, `(row, text, left, width)`, and how many chars it has.
    fn line_texts(&self, text: &str, offsets: Option<&Columns>) -> (usize, Vec<(usize, String, f32, f32)>) {
        match offsets {
            Some(Columns::Long(long)) => (
                long.chars,
                vec![(0, long.text.clone(), long.left(), line_width(&long.offsets))],
            ),
            Some(Columns::Wrapped(wrapped)) => (
                wrapped.rows.last().map_or(0, |row| row.chars.end),
                wrapped
                    .rows
                    .iter()
                    .enumerate()
                    .filter_map(|(index, row)| {
                        let (text, offsets) = row.shaped.as_ref()?;
                        Some((index, text.clone(), 0.0, line_width(offsets)))
                    })
                    .collect(),
            ),
            _ => {
                let columns = text.chars().count();
                (
                    columns,
                    vec![(
                        0,
                        expand_tabs(text, self.tab_width).0,
                        0.0,
                        row_width(offsets, 0, columns),
                    )],
                )
            }
        }
    }

    pub(super) fn line<Msg: Clone + 'static>(
        &self,
        block: &RowBlock,
        rows: &Rows,
        (line, text): (usize, &str),
        offsets: Option<&Columns>,
        popup: &mut Option<Element<Msg>>,
    ) -> Element<Msg> {
        let (columns, texts) = self.line_texts(text, offsets);
        let shown = Shown {
            text,
            chars: columns,
            columns: offsets,
        };
        let mut children = self.match_boxes(line, shown);
        children.extend(self.selection_boxes(line, shown));
        let colored = self.colored(line, text, offsets);
        for (row, text, left, width) in texts.into_iter().filter(|text| !text.1.is_empty()) {
            let key = match row {
                0 => format!("{}-line-{line}", self.key),
                _ => format!("{}-line-{line}-{row}", self.key),
            };
            children.push(
                Element::text(key, text)
                    .layout(absolute(
                        self.text_left() + left,
                        self.row_top(row),
                        width.ceil() + 4.0,
                        None,
                    ))
                    .style(colored.style(
                        row,
                        Style {
                            typography: Some(token(self.typography)),
                            ..Style::default()
                        },
                    )),
            );
        }
        if self.caret.line == line {
            if let Some((composed, length, _)) = self.composed() {
                let from = self.caret.column;
                let mut lines = vec![("composition", (from, from + length), COMPOSITION_LINE)];
                if let Some(segment) = self.cx.composition_segment(self.key) {
                    let chars = |byte: usize| composed.get(..byte).map_or(0, |head| head.chars().count());
                    let active = (from + chars(segment.start), from + chars(segment.end));
                    lines.push(("composition-active", active, ACTIVE_SEGMENT_LINE));
                }
                for (name, range, thickness) in lines {
                    let parts = self.covered(shown, range);
                    children.extend(parts.into_iter().enumerate().map(|(part, (row, left, right))| {
                        Element::new(numbered(format!("{}-{name}", self.key), part), Role::Group)
                            .layout(absolute(
                                self.text_left() + left,
                                self.row_top(row) + self.row_height() - thickness - 1.0,
                                right - left,
                                Some(thickness),
                            ))
                            .style(filled(color::ON_SURFACE))
                    }));
                }
            }
            let (row, x) = place(offsets, self.shown_column());
            children.push(
                Element::new(format!("{}-caret", self.key), Role::Caret)
                    .layout(absolute(
                        self.text_left() + self.caret_in_sight(x),
                        self.row_top(row),
                        CARET_WIDTH,
                        Some(self.row_height()),
                    ))
                    .style(filled(color::ON_SURFACE))
                    .with_children(popup.take()),
            );
        }
        if self.gutter {
            children.push(self.gutter(line));
        }
        let height = offsets.map_or(1, Columns::rows) as f32 * self.row_height();
        Element::new(format!("{}-row-{line}", self.key), Role::Group)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(block.row_top(usize::try_from(rows.first_row(line)).unwrap_or(usize::MAX))),
                    left: Some(0.0),
                    right: Some(0.0),
                    bottom: None,
                },
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(height),
                },
                overflow_x: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .with_children(children)
    }

    /// The line number on an opaque strip that follows the horizontal scroll, so text slides under it; it is the last
    /// child of the row because later children are painted on top.
    fn gutter<Msg: Clone + 'static>(&self, line: usize) -> Element<Msg> {
        Element::container(format!("{}-gutter-{line}", self.key))
            .layout(absolute(
                self.scroll.x as f32,
                0.0,
                self.text_left() - 2.0,
                Some(self.row_height()),
            ))
            .style(filled(color::SURFACE))
            .child(
                Element::text(format!("{}-no-{line}", self.key), format!("{:>5}", line + 1))
                    .layout(absolute(0.0, 0.0, self.gutter_width(), None))
                    .style(mono(Some(color::ON_SURFACE_MUTED))),
            )
    }

    /// A faint box behind each match that has a part on this line; the selection is drawn over the one it is on.
    fn match_boxes<Msg: Clone + 'static>(&self, line: usize, shown: Shown<'_>) -> Vec<Element<Msg>> {
        if self.matches.is_empty() {
            return Vec::new();
        }
        let Range { start, end } = self.editor.buffer().line_range(line);
        let first = self.matches.partition_point(|range| range.end <= start);
        let here = self.matches.iter().enumerate().skip(first);
        here.take_while(|(_, range)| range.start < end)
            .flat_map(|(index, range)| {
                let part = range.start.max(start) - start..range.end.min(end) - start;
                let part = self.moved_by_composing(line, part);
                let parts = self.covered(shown, (part.start, part.end)).into_iter().enumerate();
                parts.map(move |(part, (row, left, right))| {
                    Element::container(numbered(format!("{}-match-{line}-{index}", self.key), part))
                        .layout(absolute(
                            self.text_left() + left,
                            self.row_top(row),
                            right - left,
                            Some(self.row_height()),
                        ))
                        .style(faint(color::WARNING))
                })
            })
            .collect()
    }

    /// One filled box per selection part on this line; a selected line break is drawn as one extra column.
    fn selection_boxes<Msg: Clone + 'static>(&self, line: usize, shown: Shown<'_>) -> Vec<Element<Msg>> {
        let mut ranged = self.editor.selections().iter().filter(|s| !s.is_caret()).peekable();
        if ranged.peek().is_none() {
            return Vec::new();
        }
        let buffer = self.editor.buffer();
        let Range { start, end } = buffer.line_range(line);
        let has_break = line + 1 < buffer.len_lines();
        ranged
            .enumerate()
            .filter_map(|(index, selection)| {
                let from = selection.start().max(start);
                let to = selection.end().min(end + usize::from(has_break));
                (from < to).then(|| {
                    let part = self.moved_by_composing(line, from - start..to.min(end) - start);
                    let break_width = if to > end { CODE_CHAR_WIDTH } else { 0.0 };
                    let mut parts = self.covered(shown, (part.start, part.end));
                    if let Some(part) = parts.last_mut() {
                        part.2 += break_width;
                    }
                    parts.into_iter().enumerate().map(move |(part, (row, left, right))| {
                        Element::container(numbered(format!("{}-sel-{line}-{index}", self.key), part))
                            .layout(absolute(
                                self.text_left() + left,
                                self.row_top(row),
                                right - left,
                                Some(self.row_height()),
                            ))
                            .style(filled(color::SELECTION))
                    })
                })
            })
            .flatten()
            .collect()
    }

    /// Where row `row` of a line starts in the line's node.
    fn row_top(&self, row: usize) -> f32 {
        row as f32 * self.row_height()
    }
}

/// A key for the `part`-th piece of one thing: the plain key for the first, so a single piece keeps it.
fn numbered(key: String, part: usize) -> String {
    match part {
        0 => key,
        _ => format!("{key}-{part}"),
    }
}

fn absolute(left: f32, top: f32, width: f32, height: Option<f32>) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: Edges {
            top: Some(top),
            left: Some(left),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: height.map_or(Dimension::Auto, Dimension::Px),
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn filled(color: &'static str) -> Style {
    Style {
        fill: Some(token(color)),
        ..Style::default()
    }
}

fn faint(color: &'static str) -> Style {
    let mut style = filled(color);
    style.effects.opacity = Some(MATCH_OPACITY);
    style
}

fn mono(foreground: Option<&'static str>) -> Style {
    Style {
        typography: Some(token(typography::MONO)),
        foreground: foreground.map(token),
        ..Style::default()
    }
}
