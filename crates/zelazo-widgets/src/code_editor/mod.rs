use std::{collections::BTreeMap, ops::Range, sync::Arc};

use zelazo_app::{Element, Key, ScrollOffset, ViewCx};
use zelazo_behavior::{ensure_visible, visible_rows};
use zelazo_ir::{
    Dimension, Edges, FlexDirection, LayoutStyle, Overflow, Role, Size, Token, WritingDirection,
    tokens::{color, radius, typography},
};
use zelazo_text_core::{Editor, Position as TextPosition};

use crate::{
    editor_input::{EditorInput, handles_key},
    fill::Height,
    rows::RowBlock,
    style::boxed,
};

mod colors;
mod columns;
mod lines;
mod long;
mod selected;
mod wrap;

use columns::{Columns, expand_tabs, is_on_text, place, row_width, shown_whole, text_position};
use long::LONG_LINE;
use wrap::{Rows, row_step};

/// Height of a line: the `line_height` of the `type.mono` token in the built-in themes.
pub const CODE_ROW_HEIGHT: f32 = 18.0;
/// Advance of one column: 0.6 em of the embedded `JetBrains` Mono at the 13 px of `type.mono`. Columns are placed
/// with the shaped text's own offsets; this is the width of a selected line break and the estimate used when the
/// runtime has no text engine.
pub const CODE_CHAR_WIDTH: f32 = 7.8;
/// A tab reaches to the next multiple of this many columns unless `CodeEditor::tab_width` says otherwise.
pub const DEFAULT_TAB_WIDTH: usize = 4;
pub const CODE_GUTTER_WIDTH: f32 = 56.0;
const CARET_WIDTH: f32 = 2.0;
/// Thickness of the line under text an input method is composing.
const COMPOSITION_LINE: f32 = 1.0;
/// Padding that keeps the lines off the editor's border, so the text scrolls exactly inside it.
const BORDER: f32 = zelazo_ir::BORDER_WIDTH;
const OVERSCAN: usize = 2;
/// Columns kept visible beyond the caret when it is revealed, and room after the longest line.
const MARGIN_COLUMNS: f32 = 2.0;
/// Room wrapped rows leave for the vertical scroll bar drawn over the content.
const SCROLLBAR_ROOM: f32 = 12.0;

/// A code editor view over an [`Editor`] the application owns: line numbers, optional soft wrapping, selections and
/// the caret, and only the visible lines exist as nodes. It fills its parent unless `height` fixes its height.
/// Everything the user does comes back as an [`EditorInput`], which `apply_input` applies to the editor.
pub struct CodeEditor<'a> {
    cx: &'a ViewCx,
    editor: &'a Editor,
    key: &'a str,
    name: String,
    height: Height,
    /// As laid out last time; unknown while the first frame is being built.
    width: Option<f32>,
    scroll: ScrollOffset,
    caret: TextPosition,
    reveal: Option<u64>,
    gutter: bool,
    typography: &'static str,
    read_only: bool,
    wrap: bool,
    tab_width: usize,
    indent: Indent,
    matches: Arc<[Range<usize>]>,
    comment_mark: Option<&'a str>,
    colors: Option<Colors<'a>>,
}

/// The colored parts of a line, from its number and its text.
type Colors<'a> = Box<dyn Fn(usize, &str) -> Vec<(Range<usize>, Token)> + 'a>;

/// What the Tab key puts in at the caret.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Indent {
    /// Spaces up to the next tab stop.
    #[default]
    Spaces,
    /// One tab character.
    Tab,
}

pub fn code_editor<'a>(cx: &'a ViewCx, key: &'a str, name: impl Into<String>, editor: &'a Editor) -> CodeEditor<'a> {
    CodeEditor {
        cx,
        editor,
        key,
        name: name.into(),
        height: Height::Fill,
        width: cx.viewport(key).map(|size| size.width),
        scroll: cx.scroll(key),
        caret: editor.buffer().position(editor.selections().primary().head),
        reveal: None,
        gutter: true,
        typography: typography::MONO,
        read_only: false,
        wrap: false,
        tab_width: DEFAULT_TAB_WIDTH,
        indent: Indent::Spaces,
        matches: Arc::default(),
        comment_mark: None,
        colors: None,
    }
}

/// Where the columns of the built lines are, by line number; a line is missing when the runtime has no text engine.
type LineOffsets = BTreeMap<usize, Columns>;

impl<'a> CodeEditor<'a> {
    /// A fixed height in pixels, border included, instead of filling the parent.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Height::Px(height);
        self
    }

    /// Scrolls the caret into view whenever `request` differs from the number used last; bump it after every edit or
    /// caret move, and the user's wheel scrolling in between is left alone.
    #[must_use]
    pub fn reveal_caret(mut self, request: u64) -> Self {
        self.reveal = Some(request);
        self
    }

    /// Shows or hides the column of line numbers.
    #[must_use]
    pub fn line_numbers(mut self, shown: bool) -> Self {
        self.gutter = shown;
        self
    }

    /// The text style of the lines, `type.mono` unless set; any font works, columns come from the shaped text.
    #[must_use]
    pub fn typography(mut self, typography: &'static str) -> Self {
        self.typography = typography;
        self
    }

    /// Text that can be selected and copied but not changed: apply its input with `apply_read_only_input`.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Wraps lines at the editor's width instead of scrolling sideways. Rows break on a grid of one column's advance,
    /// after the last whitespace that fits, so wrapping is exact for a monospaced font.
    #[must_use]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// A tab character reaches to the next multiple of `columns` (at least 1); 4 unless set.
    #[must_use]
    pub fn tab_width(mut self, columns: usize) -> Self {
        self.tab_width = columns.max(1);
        self
    }

    /// What the Tab key inserts: spaces up to the next tab stop unless set.
    #[must_use]
    pub fn indent(mut self, indent: Indent) -> Self {
        self.indent = indent;
        self
    }

    /// Marks these places of the text, in order: what [`Editor::find`] found. The selected one looks selected.
    #[must_use]
    pub fn matches(mut self, matches: Arc<[Range<usize>]>) -> Self {
        self.matches = matches;
        self
    }

    /// What starts a comment to the end of the line, such as `//`: Ctrl+/ then puts it before the selected lines or
    /// takes it away.
    #[must_use]
    pub fn comment_mark(mut self, mark: &'a str) -> Self {
        self.comment_mark = Some(mark);
        self
    }

    /// Colors parts of the text, for a syntax: `colors` gets the number and the text of each line that is built and
    /// answers with byte ranges of it, in order, and the color of each. The text between keeps its color. It runs for
    /// the lines in view on every build of the view, so a lexer that must see the text from its start keeps what it
    /// found by `Editor::revision`.
    #[must_use]
    pub fn colors(mut self, colors: impl Fn(usize, &str) -> Vec<(Range<usize>, Token)> + 'a) -> Self {
        self.colors = Some(Box::new(colors));
        self
    }

    /// What the Tab key inserts at the caret, in the shown columns of its line.
    fn indent_text(&self) -> String {
        match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces => {
                let caret = self.caret;
                let line = self.editor.buffer().line_text(caret.line);
                let (_, boundaries) = expand_tabs(&line, self.tab_width);
                let column = boundaries.get(caret.column).copied().unwrap_or(0);
                " ".repeat(self.tab_width - column % self.tab_width)
            }
        }
    }

    /// What a key does to the lines of the text here, where that depends on how the editor is set up.
    fn line_key(&self) -> impl Fn(Key, zelazo_app::Modifiers) -> Option<EditorInput> + Send + Sync + 'static {
        let several = self.editor.selects_lines();
        let (indent, width) = (self.indent_text(), self.tab_width);
        let unit = match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces => " ".repeat(width),
        };
        let mark = self.comment_mark.map(str::to_owned);
        move |key, modifiers| match key {
            // Else no key would lead out of an editor with selected lines. Without them Escape is the dialog's around it.
            Key::Escape if several => Some(EditorInput::Key(key, modifiers)),
            Key::Tab if several && modifiers.shift => Some(EditorInput::UnindentLines(width)),
            Key::Tab if several => Some(EditorInput::IndentLines(unit.clone())),
            Key::Tab if !modifiers.shift => Some(EditorInput::Text(indent.clone())),
            Key::Char('/') if modifiers.ctrl => mark.clone().map(EditorInput::ToggleComment),
            _ => None,
        }
    }

    /// Where the text starts: after the line numbers when they are shown.
    fn text_left(&self) -> f32 {
        if self.gutter { CODE_GUTTER_WIDTH + 8.0 } else { 8.0 }
    }

    /// What an input method is composing at the caret, in chars: how long it is and where its own cursor is.
    fn composed(&self) -> Option<(&str, usize, usize)> {
        let (text, cursor) = self.cx.composition(self.key)?;
        let before = text.get(..cursor).map_or(0, |head| head.chars().count());
        Some((text, text.chars().count(), before))
    }

    /// The line as it is in the buffer, and on the caret's line with the composed text put in at the caret: it is
    /// shown there, but is not in the buffer until the input method commits it.
    fn shown_line(&self, line: usize) -> String {
        self.shown(line, self.editor.buffer().line_text(line))
    }

    /// `text` of `line` from the buffer as `shown_line` shows it.
    fn shown(&self, line: usize, text: String) -> String {
        let caret = self.caret;
        let Some((composed, ..)) = self.composed().filter(|_| caret.line == line) else {
            return text;
        };
        let at = text
            .char_indices()
            .nth(caret.column)
            .map_or(text.len(), |(byte, _)| byte);
        match text.split_at_checked(at) {
            Some((head, tail)) => format!("{head}{composed}{tail}"),
            None => text,
        }
    }

    /// How many chars of the buffer a `shown_line` has: all but the composed text.
    fn buffer_chars(&self, line: usize, shown: &str) -> usize {
        let composed = self.composed().filter(|_| self.caret.line == line);
        shown
            .chars()
            .count()
            .saturating_sub(composed.map_or(0, |(_, length, _)| length))
    }

    /// The caret's column in `shown_line`: after the part of the composed text the input method's cursor passed.
    fn shown_column(&self) -> usize {
        self.caret.column + self.composed().map_or(0, |(.., before)| before)
    }

    /// Where the columns of a line are: a short line shaped whole, a long one around the view, a wrapped one in rows
    /// shaped where they fall into the `shown` rows.
    fn line_columns(&self, line: usize, text: &str, rows: &Rows, shown: &std::ops::Range<usize>) -> Option<Columns> {
        if let Rows::Wrapped(wraps, _) = rows {
            return self
                .wrapped_line(line, text, (rows, wraps.grid()), shown)
                .map(Columns::Wrapped);
        }
        let chars = text.chars().count();
        if chars > LONG_LINE {
            return self.long_line(text, chars).map(Columns::Long);
        }
        self.line_offsets(text).map(Columns::Shaped)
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

    fn reveal_offsets(&mut self, rows: &Rows) {
        let caret = self.caret;
        let first = rows.first_row(caret.line);
        let shown = usize::try_from(first).unwrap_or(usize::MAX)..usize::MAX;
        let (inside, caret_x) = place(
            self.line_columns(caret.line, &self.shown_line(caret.line), rows, &shown)
                .as_ref(),
            self.shown_column(),
        );
        let row = f64::from(CODE_ROW_HEIGHT);
        let content = rows.count() as f64 * row;
        let top = (first + inside as u64) as f64 * row;
        let viewport = f64::from(self.height.inner(self.cx, self.key));
        self.scroll.y = ensure_visible(self.scroll.y, top, row, content, viewport);
        if self.wrap {
            self.scroll.x = 0.0;
        } else if let Some(width) = self.width {
            let viewport = (width - 2.0 * BORDER - self.text_left()).max(CODE_CHAR_WIDTH);
            let margin = MARGIN_COLUMNS * CODE_CHAR_WIDTH;
            let start = (caret_x - margin).max(0.0);
            self.scroll.x = ensure_visible(
                self.scroll.x,
                f64::from(start),
                f64::from(2.0 * margin),
                f64::MAX,
                f64::from(viewport),
            )
            .round();
        }
    }

    /// Width of the scrolled content: the longest built line, never less than what the current offset shows.
    fn content_width(&self, lines: &[(usize, String)], offsets: &LineOffsets) -> f32 {
        let longest = lines
            .iter()
            .map(|(line, text)| row_width(offsets.get(line), 0, self.buffer_chars(*line, text)))
            .fold(0.0, f32::max);
        let text_width = longest + MARGIN_COLUMNS * CODE_CHAR_WIDTH;
        let shown = self.scroll.x as f32 + self.width.unwrap_or(0.0) - 2.0 * BORDER - self.text_left();
        (self.text_left() + text_width.max(shown)).ceil()
    }

    /// `on_input` turns what the user did into the application's message; keys the editor does not take are not sent
    /// and keep their usual job.
    pub fn build<Msg: Clone + 'static>(
        self,
        on_input: impl Fn(EditorInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        self.build_with_popup(None, on_input)
    }

    /// [`Self::build`] with an element hung on the caret, such as the list of [`with_completion`](crate::with_completion);
    /// it is left out while the field shows no caret.
    pub fn build_with_popup<Msg: Clone + 'static>(
        self,
        popup: Option<Element<Msg>>,
        on_input: impl Fn(EditorInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        if self.cx.direction() == WritingDirection::Ltr {
            return self.build_from_left(popup, on_input);
        }
        // Code runs from the left also in a window that runs from the right.
        let editor: CodeEditor<'_> = self;
        editor.cx.directed(WritingDirection::Ltr, |cx| {
            CodeEditor { cx, ..editor }.build_from_left(popup, on_input)
        })
    }

    fn build_from_left<Msg: Clone + 'static>(
        mut self,
        mut popup: Option<Element<Msg>>,
        on_input: impl Fn(EditorInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let rows = self.rows();
        // Only for a new request: rebuilt after the user's wheel, the editor shows what the offset says.
        if self
            .reveal
            .is_some_and(|request| self.cx.is_new_scroll_request(self.key, request))
        {
            self.reveal_offsets(&rows);
        }
        let row_count = usize::try_from(rows.count()).unwrap_or(usize::MAX);
        let viewport = f64::from(self.height.inner(self.cx, self.key));
        let visible = visible_rows(row_count, f64::from(CODE_ROW_HEIGHT), viewport, self.scroll.y, OVERSCAN);
        let seen = visible_rows(row_count, f64::from(CODE_ROW_HEIGHT), viewport, self.scroll.y, 0);
        self.cx.report_visible(self.key, rows.lines_of(seen));
        let lines = rows.lines_of(visible.clone());
        let (top, bottom) = (rows.first_row(lines.start), rows.first_row(lines.end));
        let block = RowBlock::new(usize::try_from(top).unwrap_or(usize::MAX), CODE_ROW_HEIGHT).within(row_count);
        let shown: Vec<(usize, String)> = (lines.clone().zip(self.editor.buffer().line_texts(lines)))
            .map(|(line, text)| (line, self.shown(line, text)))
            .collect();
        let offsets: Arc<LineOffsets> = Arc::new(
            shown
                .iter()
                .filter_map(|(line, text)| Some((*line, self.line_columns(*line, text, &rows, &visible)?)))
                .collect(),
        );
        let content_width = if self.wrap {
            Dimension::Percent(100.0)
        } else {
            Dimension::Px(self.content_width(&shown, &offsets))
        };
        let built: Vec<Element<Msg>> = shown
            .iter()
            .map(|(line, text)| self.line(&block, &rows, (*line, text), offsets.get(line), &mut popup))
            .collect();
        let content = Element::new(format!("{}-content", self.key), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: content_width,
                    height: Dimension::Px(row_count as f32 * CODE_ROW_HEIGHT),
                },
                min_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                overflow_x: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element_of_rows(
                format!("{}-rows", self.key),
                built,
                usize::try_from(bottom - top).unwrap_or(usize::MAX),
            ));
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(BORDER),
            overflow_x: if self.wrap { Overflow::Clip } else { Overflow::Scroll },
            overflow_y: Overflow::Scroll,
            ..self.height.layout(CODE_ROW_HEIGHT)
        };
        let on_input = Arc::new(on_input);
        let (on_key, on_text, on_down, on_drag, on_drop) = (
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            on_input,
        );
        let (scroll, left) = (self.scroll, self.text_left());
        let down_map = Arc::new((rows, offsets));
        let drag_map = Arc::clone(&down_map);
        let key_map = Arc::clone(&down_map);
        let (caret, goal) = (self.caret, self.editor.row_goal());
        let line_key = self.line_key();
        let released = self.editor.is_released();
        let editor = Element::new(self.key, Role::TextArea)
            .named(self.name.clone())
            .state(zelazo_ir::State {
                read_only: self.read_only,
                ..zelazo_ir::State::default()
            })
            .layout(layout)
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::SM))
            .child(content)
            .on_key(move |key, modifiers| {
                if released && key == Key::Tab {
                    return None;
                }
                if let Some(input) = line_key(key, modifiers) {
                    return Some(on_key(input));
                }
                if let Some((position, x)) = row_step((&key_map.0, &key_map.1), (caret, goal), key, modifiers) {
                    return Some(on_key(EditorInput::Row {
                        position,
                        extend: modifiers.shift,
                        x,
                    }));
                }
                handles_key(key, modifiers).then(|| on_key(EditorInput::Key(key, modifiers)))
            })
            .on_text(move |text| on_text(EditorInput::Text(text.to_owned())))
            .on_pointer_down(move |press| {
                let (map, point) = ((&down_map.0, &*down_map.1), (press.x, press.y));
                let position = text_position(scroll, map, left, point);
                on_down(match press.clicks {
                    _ if press.long_press => EditorInput::LongPress {
                        position,
                        on_text: is_on_text(scroll, map, left, point),
                    },
                    0 | 1 => EditorInput::Pointer {
                        position,
                        extend: press.modifiers.shift,
                    },
                    2 => EditorInput::SelectWord(position),
                    _ => EditorInput::SelectLine(position),
                })
            })
            .on_drag(move |drag| {
                on_drag(EditorInput::Drag(text_position(
                    scroll,
                    (&drag_map.0, &drag_map.1),
                    left,
                    shown_whole(&drag),
                )))
            })
            .on_drop(move |_| on_drop(EditorInput::DragDone))
            .drag_scrolls_at_edges();
        match self.reveal {
            Some(request) => editor.scroll_to_point(request, self.scroll.x, self.scroll.y),
            None => editor,
        }
    }
}
