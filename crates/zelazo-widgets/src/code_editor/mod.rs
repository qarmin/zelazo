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
    rows::{RowBlock, content_height, scrolled_height},
    style::boxed,
};

mod colors;
mod columns;
mod composing;
mod lines;
mod long;
mod metrics;
mod selected;
mod turning;
mod wrap;

use columns::{Columns, Frame, is_on_text, place, row_width, shown_whole, text_position};
use long::LONG_LINE;
use metrics::Metrics;
use wrap::{Rows, row_step};

/// Height of a line of `type.mono` in the built-in themes; an editor's lines are as high as those of its own text style,
/// which a user's larger text makes taller.
pub const CODE_ROW_HEIGHT: f32 = 18.0;
/// Advance of one column: 0.6 em of the embedded `JetBrains` Mono at the 13 px of `type.mono`. Columns are placed
/// with the shaped text's own offsets; this is the width of a selected line break and the estimate used when the
/// runtime has no text engine.
pub const CODE_CHAR_WIDTH: f32 = 7.8;
/// A tab reaches to the next multiple of this many columns unless `CodeEditor::tab_width` says otherwise.
pub const DEFAULT_TAB_WIDTH: usize = 4;
/// The width of the line numbers up to `GUTTER_DIGITS` digits; a longer document gets more.
pub const CODE_GUTTER_WIDTH: f32 = 56.0;
const GUTTER_DIGITS: u32 = 7;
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

/// Lines scrolled sideways are built from a multiple of this many pixels on: near enough for an f32 to tell a fraction of
/// a pixel at the end of any line.
const SIDE_STEP: f64 = 65_536.0;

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
    /// The x of the content where the nodes of the lines start.
    side: f64,
    caret: TextPosition,
    reveal: Option<u64>,
    gutter: bool,
    typography: &'static str,
    metrics: Metrics,
    caret_line: bool,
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
        side: 0.0,
        caret: editor.buffer().position(editor.selections().primary().head),
        reveal: None,
        gutter: true,
        typography: typography::MONO,
        metrics: Metrics::of(cx, typography::MONO),
        caret_line: false,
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

    /// The text style of the lines, `type.mono` unless set; any font works, columns come from the shaped text. The lines
    /// are as high as its `line_height`, so a text style of the application's own in its theme (`type.document`, with the
    /// size the user chose) gives the editor its own size of text.
    #[must_use]
    pub fn typography(mut self, typography: &'static str) -> Self {
        self.typography = typography;
        self.metrics = Metrics::of(self.cx, typography);
        self
    }

    /// Tints the line the caret is on, across the whole editor and with its number.
    #[must_use]
    pub fn mark_caret_line(mut self, marked: bool) -> Self {
        self.caret_line = marked;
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
    /// answers with byte ranges of it, in order, and the color of each. The text between keeps its color. In the selection and on a match a color is the `-selected`
    /// one of the theme, if it has that. It runs for
    /// the lines in view on every build of the view, so a lexer that must see the text from its start keeps what it
    /// found by `Editor::revision`. A line of over 200,000 characters is not asked about.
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
                let column = self.editor.tabs(caret.line, self.tab_width).shown(caret.column);
                " ".repeat(self.tab_width - column % self.tab_width)
            }
        }
    }

    /// What a key does to the lines of the text here, where that depends on how the editor is set up.
    fn line_key(&self) -> impl Fn(Key, zelazo_app::Modifiers) -> Option<EditorInput> + Send + Sync + 'static {
        let read_only = self.read_only;
        let several = self.editor.selects_lines();
        let (indent, width) = (self.indent_text(), self.tab_width);
        let unit = match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces => " ".repeat(width),
        };
        let mark = self.comment_mark.map(str::to_owned);
        move |key, modifiers| match key {
            _ if read_only => None,
            Key::Tab if modifiers.ctrl => None,
            // Else no key would lead out of an editor with selected lines. Without them Escape is the dialog's around it.
            Key::Escape if several => Some(EditorInput::Key(key, modifiers)),
            Key::Tab if several && modifiers.shift => Some(EditorInput::UnindentLines(width)),
            Key::Tab if several => Some(EditorInput::IndentLines(unit.clone())),
            Key::Tab if !modifiers.shift => Some(EditorInput::Text(indent.clone())),
            Key::Char('/') if modifiers.ctrl => mark.clone().map(EditorInput::ToggleComment),
            _ => None,
        }
    }

    fn reveal_offsets(&mut self, rows: &Rows) {
        let caret = self.caret;
        let first = rows.first_row(caret.line);
        // Where the caret is across a wrapped line does not matter here, so no row is shaped for it.
        let (_, columns) = self.shaped(caret.line, None, rows, &(0..0));
        let (inside, caret_x) = place(columns.as_ref(), self.shown_column());
        let row = f64::from(self.row_height());
        let content = rows.count() as f64 * row;
        let top = (first + inside as u64) as f64 * row;
        let viewport = f64::from(self.height.inner(self.cx, self.key));
        self.scroll.y = ensure_visible(self.scroll.y, top, row, content, viewport);
        if self.wrap {
            self.scroll.x = 0.0;
        } else if let Some(width) = self.width {
            let viewport = (width - 2.0 * BORDER - self.text_left()).max(self.advance());
            let margin = f64::from(MARGIN_COLUMNS * self.advance());
            let end = caret_x + margin;
            let mut before = self.editor.buffer().line_chars(caret.line).take(caret.column);
            // With nothing but the indent before the caret (Home), the line shows from its start.
            let start = if end < f64::from(viewport) && before.all(char::is_whitespace) {
                0.0
            } else {
                (caret_x - margin).max(0.0)
            };
            self.scroll.x = ensure_visible(self.scroll.x, start, end - start, f64::MAX, f64::from(viewport)).round();
        }
    }

    /// Width of the scrolled content: the longest built line, never less than what the current offset shows.
    fn content_width(&self, lines: Range<usize>, offsets: &LineOffsets) -> f32 {
        let text = self.editor.buffer();
        let longest = lines
            .map(|line| row_width(offsets.get(&line), 0, text.line_len_chars(line)))
            .fold(0.0, f64::max);
        let text_width = longest + f64::from(MARGIN_COLUMNS * self.advance());
        let left = f64::from(self.text_left());
        let shown = self.scroll.x + f64::from(self.width.unwrap_or(0.0) - 2.0 * BORDER) - left;
        content_height((left + text_width.max(shown)).ceil())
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
        if let Some(y) = self.cx.hold_equal_rows(self.key, self.row_height(), true) {
            self.scroll.y = y;
        }
        let rows = self.rows();
        // Only for a new request: rebuilt after the user's wheel, the editor shows what the offset says.
        if self
            .reveal
            .is_some_and(|request| self.cx.is_new_scroll_request(self.key, request))
            && !self.editor.is_all_selected()
        {
            self.reveal_offsets(&rows);
        }
        self.side = (self.scroll.x / SIDE_STEP).floor() * SIDE_STEP;
        let row_count = usize::try_from(rows.count()).unwrap_or(usize::MAX);
        let viewport = f64::from(self.height.inner(self.cx, self.key));
        let row_height = self.row_height();
        let visible = visible_rows(row_count, f64::from(row_height), viewport, self.scroll.y, OVERSCAN);
        let seen = visible_rows(row_count, f64::from(row_height), viewport, self.scroll.y, 0);
        self.cx.report_visible(self.key, rows.lines_of(seen));
        let lines = rows.lines_of(visible.clone());
        let texts = self.editor.buffer().line_texts(lines.clone(), LONG_LINE);
        let mut offsets = LineOffsets::new();
        let mut shown = Vec::with_capacity(lines.len());
        for (line, text) in lines.clone().zip(texts) {
            let (text, columns) = self.shaped(line, text, &rows, &visible);
            offsets.extend(columns.map(|columns| (line, columns)));
            shown.push((line, text));
        }
        let offsets = Arc::new(offsets);
        let first_built = |line: usize| offsets.get(&line).map_or(0, |columns| columns.built_rows().start);
        let last_built = |line: usize| offsets.get(&line).map_or(1, |columns| columns.built_rows().end);
        let row_of = |line: usize| usize::try_from(rows.first_row(line)).unwrap_or(usize::MAX);
        let top = row_of(lines.start) + first_built(lines.start);
        let bottom = lines.clone().last().map_or(top, |line| row_of(line) + last_built(line));
        let block = RowBlock::new(top, row_height).within(row_count).beside(self.side);
        let content_width = if self.wrap {
            Dimension::Percent(100.0)
        } else {
            Dimension::Px(self.content_width(lines, &offsets))
        };
        let built: Vec<Element<Msg>> = shown
            .iter()
            .map(|(line, text)| self.line(&block, &rows, (*line, text), offsets.get(line), &mut popup))
            .collect();
        let height = row_count as f64 * f64::from(row_height);
        let content = Element::new(format!("{}-content", self.key), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: content_width,
                    height: Dimension::Px(content_height(height)),
                },
                min_size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Auto,
                },
                overflow_x: Overflow::Clip,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element_of_rows(format!("{}-rows", self.key), built, bottom.saturating_sub(top)));
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(BORDER),
            overflow_x: if self.wrap { Overflow::Clip } else { Overflow::Scroll },
            overflow_y: Overflow::Scroll,
            ..self
                .height
                .layout(row_height)
                .with_scrolled_height(scrolled_height(height, BORDER))
        };
        let on_input = Arc::new(on_input);
        let (on_key, on_text, on_down, on_drag, on_drop) = (
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            Arc::clone(&on_input),
            on_input,
        );
        let frame = Frame {
            scroll: self.scroll,
            left: self.text_left(),
            row_height,
        };
        let down_map = Arc::new((rows, offsets));
        let drag_map = Arc::clone(&down_map);
        let key_map = Arc::clone(&down_map);
        let (caret, goal) = (self.caret, self.editor.row_goal());
        let line_key = self.line_key();
        let turning = self.turning_line(&key_map.0);
        let (released, read_only) = (self.editor.is_released(), self.read_only);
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
                if (released || read_only) && key == Key::Tab {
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
                if let Some(input) = turning.as_ref().and_then(|line| line.input(key, modifiers)) {
                    return Some(on_key(input));
                }
                handles_key(key, modifiers).then(|| on_key(EditorInput::Key(key, modifiers)))
            })
            .on_text(move |text| on_text(EditorInput::Text(text.to_owned())))
            .on_pointer_down(move |press| {
                let (map, point) = ((&down_map.0, &*down_map.1), (press.x, press.y));
                let position = text_position(frame, map, point);
                on_down(match press.clicks {
                    _ if press.long_press => EditorInput::LongPress {
                        position,
                        on_text: is_on_text(frame, map, point),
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
                    frame,
                    (&drag_map.0, &drag_map.1),
                    shown_whole(frame, &drag),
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
