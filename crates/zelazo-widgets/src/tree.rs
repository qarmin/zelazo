use std::ops::Range;
use std::sync::Arc;

use zelazo_app::{Element, EventData, Handler, Space, ViewCx};
use zelazo_behavior::{ensure_visible, visible_rows};
use zelazo_ir::tokens::{color, typography};
use zelazo_ir::{
    Align, BORDER_WIDTH, Dimension, Edges, EventKind, FlexDirection, LayoutStyle, Overflow, Position, Role, Shown,
    Size, State, Style,
};

use crate::rows::RowBlock;
use crate::style::{colored, list_frame, token};
use crate::tree_state::{TreeInput, TreeKeys, TreeRow};

/// The row at `y` in the tree's coordinates, or `None` below the last row.
fn row_at(y: f32, scroll_y: f64, count: usize, height: f32) -> Option<usize> {
    let at = (f64::from(y - BORDER_WIDTH) + scroll_y) / f64::from(height);
    (at >= 0.0 && at < count as f64).then_some(at.floor() as usize)
}

/// Width of the disclosure mark in front of a label; a press inside it expands or collapses the row.
const MARK: f32 = 16.0;
const OVERSCAN: usize = 2;

/// An expandable tree over any number of visible rows: the application flattens its hierarchy (see
/// [`crate::flatten_tree`]) and only the rows on screen become nodes. Like the table it is one focus target: a press
/// selects a row or, on the mark, expands it; the keys walk and open the hierarchy.
pub struct TreeView<'a> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    rows: &'a [TreeRow],
    height: f32,
    selected: Option<usize>,
    reveal: Option<u64>,
    disabled: bool,
    row_height: f32,
    indent: f32,
}

pub fn tree_view<'a>(
    cx: &'a ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    rows: &'a [TreeRow],
    height: f32,
) -> TreeView<'a> {
    TreeView {
        cx,
        key: key.into(),
        name: name.into(),
        rows,
        height,
        selected: None,
        reveal: None,
        disabled: false,
        row_height: cx.controls().tree_row,
        indent: cx.controls().tree_indent,
    }
}

impl TreeView<'_> {
    /// A disabled tree looks muted and ignores the pointer and the keys; it still scrolls.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The height of every row instead of the theme's `space.tree_row`.
    #[must_use]
    pub fn row_height(mut self, height: f32) -> Self {
        self.row_height = height;
        self
    }

    /// How far each level is moved right instead of the theme's `space.tree_indent`.
    #[must_use]
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    #[must_use]
    pub fn selected(mut self, row: Option<usize>) -> Self {
        self.selected = row;
        self
    }

    /// Scrolls the selected row into view whenever `request` changes (see `Element::scroll_to`).
    #[must_use]
    pub fn reveal_selected(mut self, request: u64) -> Self {
        self.reveal = Some(request);
        self
    }

    fn viewport(&self) -> f32 {
        (self.height - 2.0 * BORDER_WIDTH).max(self.row_height)
    }

    fn mark_left(&self, depth: usize) -> f32 {
        self.cx.space(Space::Xs) + depth as f32 * self.indent
    }

    pub fn build<Msg: 'static>(self, on_input: impl Fn(TreeInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TreeInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let scroll = self.cx.scroll(&self.key);
        let row = f64::from(self.row_height);
        let viewport = f64::from(self.viewport());
        // Only for a new request: rebuilt after the user's wheel, the rows follow the offset, not the selection.
        let new_request = self
            .reveal
            .filter(|&request| self.cx.is_new_scroll_request(&self.key, request));
        let wanted = new_request.zip(self.selected).map(|(request, selected)| {
            let top = selected as f64 * row;
            (
                request,
                ensure_visible(scroll.y, top, row, self.rows.len() as f64 * row, viewport),
            )
        });
        let scroll_y = wanted.map_or(scroll.y, |(_, y)| y);
        let visible = visible_rows(self.rows.len(), row, viewport, scroll_y, OVERSCAN);
        self.cx
            .report_visible(&self.key, visible_rows(self.rows.len(), row, viewport, scroll_y, 0));
        let block = RowBlock::new(visible.start, self.row_height).within(self.rows.len());
        let touched = self.touched_row(scroll.y);
        let built: Vec<Element<Msg>> = visible
            .clone()
            .map(|index| {
                let shown = touched.filter(|&(row, _)| row == index).map(|(_, shown)| shown);
                self.row(&block, index, shown)
            })
            .collect();
        let content = Element::new(format!("{}-content", self.key), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.rows.len() as f32 * self.row_height),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element(format!("{}-rows", self.key), built));
        let pointer = self.pointer_handler(scroll_y, visible, Arc::clone(&on_input));
        let keys = TreeKeys::new(self.rows, self.selected);
        let page = (viewport / row).floor() as usize;
        let tree = Element::new(self.key.as_str(), Role::Tree)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(self.height),
                },
                padding: Edges::all(BORDER_WIDTH),
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Scroll,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(list_frame())
            .on_event(pointer, EventKind::PointerDown)
            .on_key(move |key, _| keys.input(key, page).map(|input| on_input(input)))
            .child(content);
        match wanted {
            Some((request, y)) => tree.scroll_to(request, y),
            None => tree,
        }
    }

    /// The row under the pointer and whether a press is down on it, shown with the theme's `-hover` and `-pressed`
    /// colors; the rows themselves do not hear the pointer, the tree does.
    fn touched_row(&self, scroll_y: f64) -> Option<(usize, Shown)> {
        if self.disabled {
            return None;
        }
        let (_, y) = self.cx.pointer_over(&self.key)?;
        let row = row_at(y, scroll_y, self.rows.len(), self.row_height)?;
        let shown = if self.cx.is_pressed(&self.key) {
            Shown::Pressed
        } else {
            Shown::Hovered
        };
        Some((row, shown))
    }

    /// A press on a row selects it, on its mark expands or collapses it, and a second click activates it. Only the
    /// rows built can be pressed, so only their marks are kept: a tree of a million rows is built in every frame.
    fn pointer_handler<Msg: 'static>(
        &self,
        scroll_y: f64,
        built: Range<usize>,
        on_input: Arc<dyn Fn(TreeInput) -> Msg + Send + Sync>,
    ) -> Handler<Msg> {
        let first = built.start;
        let marks: Vec<Option<f32>> = self
            .rows
            .get(built)
            .unwrap_or_default()
            .iter()
            .map(|row| row.has_children.then(|| self.mark_left(row.depth)))
            .collect();
        let (count, height) = (self.rows.len(), self.row_height);
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let index = row_at(press.y, scroll_y, count, height)?;
            let x = press.x - BORDER_WIDTH;
            let on_mark = index
                .checked_sub(first)
                .and_then(|built| marks.get(built).copied())
                .flatten()
                .is_some_and(|left| x >= left && x < left + MARK);
            Some(on_input(match (on_mark, press.clicks) {
                (true, _) => TreeInput::Toggle(index),
                (false, clicks) if clicks >= 2 => TreeInput::Activate(index),
                (false, _) => TreeInput::Select(index),
            }))
        }))
    }

    fn row<Msg: 'static>(&self, block: &RowBlock, index: usize, shown: Option<Shown>) -> Element<Msg> {
        let Some(row) = self.rows.get(index) else {
            return Element::container(format!("{}-row-{index}", self.key));
        };
        let selected = self.selected == Some(index);
        let key = format!("{}-row-{index}", self.key);
        let mut children = Vec::with_capacity(2);
        let mark = match (row.has_children, row.expanded) {
            (true, true) => "\u{25BC}",
            (true, false) => "\u{25B6}",
            (false, _) => "",
        };
        // Noto Sans has no triangles and there is no font fallback in tests; the mono face has them.
        children.push(
            Element::text(format!("{key}-mark"), mark)
                .layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(MARK),
                        height: Dimension::Auto,
                    },
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    typography: Some(token(typography::MONO)),
                    foreground: Some(token(color::ON_SURFACE_MUTED)),
                    ..Style::default()
                }),
        );
        // One line, cut by the row: a long name wrapping would spill out of the row's fixed height.
        children.push(
            Element::text(format!("{key}-label"), row.label.clone()).layout(LayoutStyle {
                shrink: 0.0,
                ..LayoutStyle::default()
            }),
        );
        Element::new(key, Role::TreeItem)
            .named(row.label.clone())
            .state(State {
                selected,
                expanded: row.has_children.then_some(row.expanded),
                ..State::default()
            })
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(block.row_top(index)),
                    left: Some(0.0),
                    right: Some(0.0),
                    bottom: None,
                },
                size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(self.row_height),
                },
                padding: Edges {
                    left: self.mark_left(row.depth),
                    ..Edges::default()
                },
                align_items: Align::Center,
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(match shown {
                Some(shown) => colored(Some(color::SURFACE), None).shown_as(shown),
                None => colored(Some(color::SURFACE), None),
            })
            .with_children(children)
    }
}
