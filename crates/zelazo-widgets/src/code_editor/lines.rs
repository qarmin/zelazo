//! The nodes of one line: its text, row by row when it wraps, the selection, the caret, the composed text and the
//! line number.

use std::{ops::Range, sync::Arc};

use zelazo_app::Element;
use zelazo_behavior::line_width;
use zelazo_ir::{Dimension, Edges, LayoutStyle, Overflow, Position, Role, Size, Style, tokens::color};

use super::{
    CARET_WIDTH, COMPOSITION_LINE, CodeEditor,
    columns::{Columns, expand_tabs, place, row_width},
    metrics::line_number,
    selected::{SelectedPart, Shown},
    wrap::Rows,
};
use crate::{rows::RowBlock, style::token};

/// The line under the segment an input method converts now, thicker than the one under the rest (egui's widths).
const ACTIVE_SEGMENT_LINE: f32 = 2.0;
/// Percent: the marks of found places, faint enough for the text on them in every theme.
const MATCH_OPACITY: u8 = 24;
/// The tint of the caret's line: `color::ON_SURFACE`, faint enough to stay behind a selection and a found place.
const CARET_LINE: &str = "color.on_surface/6";

impl CodeEditor<'_> {
    /// A line to build: its text (of a long one what is in view) and where its columns are, which is unknown only without
    /// a text engine. A short line is shaped whole, a long one around the view, a wrapped one in the rows that fall into
    /// the `shown` ones. `text` is what the buffer holds of a line short enough to copy.
    pub(super) fn shaped(
        &self,
        line: usize,
        text: Option<String>,
        rows: &Rows,
        shown: &Range<usize>,
    ) -> (String, Option<Columns>) {
        let long = if text.is_some() { None } else { self.long_text(line) };
        if let (Some(long), Rows::Lines(_)) = (&long, rows) {
            let long = self.long_line(long);
            return (long.text.clone(), Some(Columns::Long(long)));
        }
        let text = match (&long, text) {
            (Some(_), _) => String::new(),
            (None, Some(text)) => self.shown(line, text),
            (None, None) => self.shown_line(line),
        };
        let Rows::Wrapped(wraps, _) = rows else {
            let columns = self.line_offsets(&text).map(Columns::Shaped);
            return (text, columns);
        };
        let wrapped = self.wrapped_line(line, (&text, long.as_ref()), (rows, wraps.grid()), shown);
        let text = match long {
            Some(_) => wrapped.shaped_rows().map(|(_, text, _)| text).collect(),
            None => text,
        };
        (text, Some(Columns::Wrapped(wrapped)))
    }

    /// Caret offsets of a line by its own chars; a tab is as wide as the spaces it is shown as.
    fn line_offsets(&self, text: &str) -> Option<Arc<[f32]>> {
        if !text.contains('\t') {
            return self.cx.caret_offsets(text, self.typography);
        }
        let (shown, boundaries) = expand_tabs(text, self.tab_width);
        let offsets = self.cx.caret_offsets(&shown, self.typography)?;
        let last = offsets.last().copied().unwrap_or(0.0);
        Some(
            boundaries
                .iter()
                .map(|&boundary| offsets.get(boundary).copied().unwrap_or(last))
                .collect(),
        )
    }

    /// The texts a line shows, `(row, text, left, width)`, and how many chars it has.
    fn line_texts(&self, text: &str, offsets: Option<&Columns>) -> (usize, Vec<(usize, String, f64, f64)>) {
        match offsets {
            Some(Columns::Long(long)) => (
                long.chars,
                vec![(0, long.text.clone(), long.left(), line_width(&long.offsets).into())],
            ),
            Some(Columns::Wrapped(wrapped)) => {
                let rows = wrapped.shaped_rows();
                let texts = rows.map(|(row, text, offsets)| (row, text.to_owned(), 0.0, line_width(offsets).into()));
                (wrapped.chars, texts.collect())
            }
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
        let matched = self.matched_parts(line);
        let mut children = self.match_boxes(line, shown, &matched);
        let selected = self.selected_parts(line);
        children.extend(self.selection_boxes(line, shown, &selected));
        let on_boxes = matched.into_iter().map(|(_, chars)| chars);
        let on_boxes = on_boxes.chain(selected.iter().map(|part| part.chars.clone()));
        let colored = self.colored(line, text, offsets, on_boxes.collect());
        for (row, text, left, width) in texts.into_iter().filter(|text| !text.1.is_empty()) {
            let key = match row {
                0 => format!("{}-line-{line}", self.key),
                _ => format!("{}-line-{line}-{row}", self.key),
            };
            children.push(
                Element::text(key, text)
                    .layout(absolute(
                        self.beside(left),
                        self.row_top(offsets, row),
                        width.ceil() as f32 + 4.0,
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
                        let (left, width) = self.across((left, right));
                        let top = self.row_top(offsets, row) + self.row_height() - thickness - 1.0;
                        Element::new(numbered(format!("{}-{name}", self.key), part), Role::Group)
                            .layout(absolute(left, top, width, Some(thickness)))
                            .style(filled(color::ON_SURFACE))
                    }));
                }
            }
            let (row, x) = place(offsets, self.shown_column());
            let focused = self.cx.is_focused(self.key);
            children.push(
                Element::new(format!("{}-caret", self.key), Role::Caret)
                    .layout(absolute(
                        self.beside(self.caret_in_sight(x)),
                        self.row_top(offsets, row),
                        CARET_WIDTH,
                        Some(self.row_height()),
                    ))
                    // The node stays without the focus: popups are placed by it.
                    .style(if focused {
                        filled(color::ON_SURFACE)
                    } else {
                        Style::default()
                    })
                    .with_children(popup.take()),
            );
        }
        children.extend(self.drop_mark(line, offsets));
        if self.gutter {
            children.push(self.gutter(line));
        }
        let built = offsets.map_or(0..1, Columns::built_rows);
        let first_row = usize::try_from(rows.first_row(line)).unwrap_or(usize::MAX);
        let height = built.len() as f32 * self.row_height();
        let row = Element::new(format!("{}-row-{line}", self.key), Role::Group)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(block.row_top(first_row.saturating_add(built.start))),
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
            .with_children(children);
        if self.marks(line) {
            row.style(filled(CARET_LINE))
        } else {
            row
        }
    }

    fn marks(&self, line: usize) -> bool {
        self.caret_line && self.caret.line == line
    }

    /// The line number on an opaque strip that follows the horizontal scroll, so text slides under it; it is the last
    /// child of the row because later children are painted on top.
    fn gutter<Msg: Clone + 'static>(&self, line: usize) -> Element<Msg> {
        let number = Element::text(format!("{}-no-{line}", self.key), line_number(line))
            .layout(absolute(0.0, 0.0, self.gutter_width(), None))
            .style(Style {
                typography: Some(token(self.metrics.numbers)),
                foreground: Some(token(color::ON_SURFACE_MUTED)),
                ..Style::default()
            });
        let width = self.text_left() - 2.0;
        let tint = self.marks(line).then(|| {
            Element::container(format!("{}-gutter-tint", self.key))
                .layout(absolute(0.0, 0.0, width, Some(self.row_height())))
                .style(filled(CARET_LINE))
        });
        Element::container(format!("{}-gutter-{line}", self.key))
            .layout(absolute(
                (self.scroll.x - self.side) as f32,
                0.0,
                width,
                Some(self.row_height()),
            ))
            .style(filled(color::SURFACE))
            .with_children(tint)
            .child(number)
    }

    /// A faint box behind each match that has a part on this line; the selection is drawn over the one it is on.
    fn match_boxes<Msg: Clone + 'static>(
        &self,
        line: usize,
        shown: Shown<'_>,
        matched: &[(usize, Range<usize>)],
    ) -> Vec<Element<Msg>> {
        let boxes = matched.iter().flat_map(|(index, part)| {
            let parts = self.covered(shown, (part.start, part.end)).into_iter().enumerate();
            parts.map(move |(part, (row, left, right))| {
                Element::container(numbered(format!("{}-match-{line}-{index}", self.key), part))
                    .layout(self.behind(shown, row, (left, right)))
                    .style(faint(color::WARNING))
            })
        });
        boxes.collect()
    }

    /// One filled box per selection part on this line; a selected line break is drawn as one extra column.
    fn selection_boxes<Msg: Clone + 'static>(
        &self,
        line: usize,
        shown: Shown<'_>,
        selected: &[SelectedPart],
    ) -> Vec<Element<Msg>> {
        let boxes = selected.iter().flat_map(|selected| {
            let break_width = if selected.has_break { self.advance() } else { 0.0 };
            let mut parts = self.covered(shown, (selected.chars.start, selected.chars.end));
            if let Some(part) = parts.last_mut() {
                part.2 += f64::from(break_width);
            }
            let index = selected.selection;
            parts.into_iter().enumerate().map(move |(part, (row, left, right))| {
                Element::container(numbered(format!("{}-sel-{line}-{index}", self.key), part))
                    .layout(self.behind(shown, row, (left, right)))
                    .style(filled(color::SELECTION))
            })
        });
        boxes.collect()
    }

    /// Where row `row` of a line starts in the line's node.
    pub(super) fn row_top(&self, columns: Option<&Columns>, row: usize) -> f32 {
        let first = columns.map_or(0, |columns| columns.built_rows().start);
        row.saturating_sub(first) as f32 * self.row_height()
    }

    /// Where `x` of the text is in the line's node.
    pub(super) fn beside(&self, x: f64) -> f32 {
        (f64::from(self.text_left()) + x - self.side) as f32
    }

    /// The left edge and the width in the line's node of what covers `left..right` of the text.
    fn across(&self, (left, right): (f64, f64)) -> (f32, f32) {
        let from = left.max(self.side - f64::from(self.text_left()));
        (self.beside(from), (right - from).max(0.0) as f32)
    }

    /// The box behind the text from `left` to `right` in a row.
    fn behind(&self, line: Shown<'_>, row: usize, across: (f64, f64)) -> LayoutStyle {
        let (left, width) = self.across(across);
        absolute(left, self.row_top(line.columns, row), width, Some(self.row_height()))
    }
}

/// A key for the `part`-th piece of one thing: the plain key for the first, so a single piece keeps it.
fn numbered(key: String, part: usize) -> String {
    match part {
        0 => key,
        _ => format!("{key}-{part}"),
    }
}

pub(super) fn absolute(left: f32, top: f32, width: f32, height: Option<f32>) -> LayoutStyle {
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

pub(super) fn filled(color: &'static str) -> Style {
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
