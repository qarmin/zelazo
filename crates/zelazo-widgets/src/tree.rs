use std::{collections::BTreeSet, ops::Range, sync::Arc};

use zelazo_app::{Element, EventData, Handler, Key, Space, ViewCx};
use zelazo_behavior::{ensure_visible, visible_rows};
use zelazo_ir::{
    Align, BORDER_WIDTH, Dimension, Edges, EventKind, Extent, FlexDirection, LayoutStyle, NodeKey, Overflow, Position,
    Role, Shown, Size, State, WritingDirection,
    tokens::{color, typography},
};

use crate::{
    direction::{onward_and_back_keys, sides},
    fill::Height,
    rows::{RowBlock, content_height, scrolled_height},
    select_steps::{pressed_step, reached_step, select_key},
    style::{colored, list_frame},
    tooltip::with_tooltip,
    tree_mark::{MARK, Marks, mark},
    tree_state::{TreeInput, TreeKeys, TreeMenu, TreeRow, branches, typed_letter},
};

/// The row at `y` in the tree's coordinates, or `None` below the last row.
fn row_at(y: f32, scroll_y: f64, count: usize, height: f32) -> Option<usize> {
    let at = (f64::from(y - BORDER_WIDTH) + scroll_y) / f64::from(height);
    (at >= 0.0 && at < count as f64).then_some(at.floor() as usize)
}

const OVERSCAN: usize = 2;

/// An expandable tree over any number of visible rows: the application flattens its hierarchy (see
/// [`crate::flatten_tree`]) and only the rows on screen become nodes. Like the table it is one focus target: a press
/// selects a row or, on the mark, expands it; the keys walk and open the hierarchy, and letters go to the row whose
/// label starts with them. A label the tree is too narrow for ends in an ellipsis and a hint says the whole. It fills its parent; `height` fixes the height instead. A closed branch over which something dragged (`Element::carries`) stays opens.
pub struct TreeView<'a> {
    cx: &'a ViewCx,
    key: String,
    name: String,
    rows: &'a [TreeRow],
    height: Height,
    selected: Option<usize>,
    chosen: Option<&'a BTreeSet<String>>,
    reveal: Option<u64>,
    disabled: bool,
    row_height: f32,
    indent: f32,
    hears_menu: bool,
}

pub fn tree_view<'a>(
    cx: &'a ViewCx,
    key: impl Into<String>,
    name: impl Into<String>,
    rows: &'a [TreeRow],
) -> TreeView<'a> {
    TreeView {
        cx,
        key: key.into(),
        name: name.into(),
        rows,
        height: Height::Fill,
        selected: None,
        chosen: None,
        reveal: None,
        disabled: false,
        row_height: cx.controls().tree_row,
        indent: cx.controls().tree_indent,
        hears_menu: false,
    }
}

impl<'a> TreeView<'a> {
    /// A fixed height in pixels, border included, instead of filling the parent.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = Height::Px(height);
        self
    }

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

    /// How far each level is moved from the start of the row instead of the theme's `space.tree_indent`. Rows deeper
    /// than the tree's width allows line up at the deepest indent that still shows the mark and the start of the label.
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

    /// Any number of rows can be selected and these are, by id (`TreeState::chosen`); `selected` is the row the keys go
    /// on from. Presses and keys do what they do in [`crate::Table::selects_many`] and arrive as [`TreeInput::Choose`];
    /// Space selects then, and only Left, Right and the mark open and close a branch.
    #[must_use]
    pub fn selects_many(mut self, chosen: &'a BTreeSet<String>) -> Self {
        self.chosen = Some(chosen);
        self
    }

    /// The other button of the mouse, a long press of a finger and the menu key ask for a menu ([`TreeInput::Menu`]);
    /// without it they go on to whatever is around the tree.
    #[must_use]
    pub fn hears_menu(mut self, hears: bool) -> Self {
        self.hears_menu = hears;
        self
    }

    /// Scrolls the selected row into view whenever `request` changes (see `Element::scroll_to`).
    #[must_use]
    pub fn reveal_selected(mut self, request: u64) -> Self {
        self.reveal = Some(request);
        self
    }

    fn viewport(&self) -> f32 {
        self.height.inner(self.cx, &self.key).max(self.row_height)
    }

    fn marks(&self) -> Marks {
        let laid = self.cx.viewport(&self.key);
        Marks::new(self.cx, self.indent, laid.map(|laid| laid.width - 2.0 * BORDER_WIDTH))
    }

    pub fn build<Msg: 'static>(self, on_input: impl Fn(TreeInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        self.build_icons(|_, _| None, on_input)
    }

    /// Like [`Self::build`], with an element between the mark and the label of the rows `icon` gives one for (a
    /// folder icon); it gets the row index and the row, and the keys of what it builds must be unique in the window.
    pub fn build_icons<Msg: 'static>(
        self,
        icon: impl Fn(usize, &TreeRow) -> Option<Element<Msg>>,
        on_input: impl Fn(TreeInput) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let on_input: Arc<dyn Fn(TreeInput) -> Msg + Send + Sync> = Arc::new(on_input);
        let mut scroll = self.cx.scroll(&self.key);
        if let Some(y) = self.cx.hold_equal_rows(&self.key, self.row_height, true) {
            scroll.y = y;
        }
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
                self.row(&block, index, shown, &icon, &on_input)
            })
            .collect();
        let total = self.rows.len() as f64 * row;
        let content = Element::new(NodeKey::joined(&self.key, "-content"), Role::Group)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Px(content_height(total)),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(block.element(NodeKey::joined(&self.key, "-rows"), built));
        let pointer = self.pointer_handler(scroll_y, visible, Arc::clone(&on_input));
        let keys = TreeKeys::new(self.rows, self.selected);
        let (cursor, count, many) = (self.selected, self.rows.len(), self.chosen.is_some());
        let page = (viewport / row).floor() as usize;
        let clock = self.cx.clock().clone();
        let (onward_key, back_key) = onward_and_back_keys(self.cx);
        let opens_menu = (self.hears_menu && !self.disabled).then(|| Arc::clone(&on_input));
        let height = self.row_height;
        let tree = Element::new(self.key.as_str(), Role::Tree)
            .named(self.name)
            .state(State {
                disabled: self.disabled,
                extent: many.then(|| Box::new(Extent::Items { count, many })),
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(BORDER_WIDTH),
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Scroll,
                ..self
                    .height
                    .layout(self.row_height)
                    .with_scrolled_height(scrolled_height(total, BORDER_WIDTH))
            })
            .style(list_frame())
            .on_event(pointer, EventKind::PointerDown)
            .on_key(move |key, modifiers| {
                let chosen = many.then(|| select_key(key, modifiers, cursor, count)).flatten();
                if let Some(step) = chosen {
                    return Some(on_input(TreeInput::Choose(step)));
                }
                let at_ms = clock.now_ms();
                let letter = || typed_letter(key, modifiers).map(|letter| TreeInput::Letter { letter, at_ms });
                let key = match key {
                    _ if key == onward_key => Key::Right,
                    _ if key == back_key => Key::Left,
                    _ => key,
                };
                let input = keys.input(key, page).map(|input| match input {
                    TreeInput::Select(row) if many => TreeInput::Choose(reached_step(row, modifiers)),
                    input => input,
                });
                input.or_else(letter).map(|input| on_input(input))
            })
            .child(content);
        let tree = match opens_menu {
            Some(on_input) => tree.on_context_menu(move |press| {
                on_input(TreeInput::Menu(TreeMenu {
                    row: row_at(press.y, scroll_y, count, height),
                    x: press.window_x,
                    y: press.window_y,
                }))
            }),
            None => tree,
        };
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
        let marks = self.marks();
        let branches = branches(self.rows, built);
        let (count, height, many) = (self.rows.len(), self.row_height, self.chosen.is_some());
        // From the right the marks are measured from the right edge.
        let width = match self.cx.direction() {
            WritingDirection::Ltr => None,
            WritingDirection::Rtl => self.cx.viewport(&self.key).map(|laid| laid.width),
        };
        Handler::Map(Arc::new(move |data: &EventData| {
            let EventData::PointerDown(press) = data else {
                return None;
            };
            let index = row_at(press.y, scroll_y, count, height)?;
            let x = width.map_or(press.x, |width| width - press.x) - BORDER_WIDTH;
            let on_mark = index
                .checked_sub(first)
                .and_then(|built| branches.get(built).copied())
                .flatten()
                .is_some_and(|depth| marks.hit(depth, x));
            let changes_selection = many && (press.modifiers.ctrl || press.modifiers.shift);
            Some(on_input(if on_mark {
                TreeInput::Toggle(index)
            } else if press.clicks == 2 && !changes_selection {
                TreeInput::Activate(index)
            } else if many {
                TreeInput::Choose(pressed_step(index, press.modifiers))
            } else {
                TreeInput::Select(index)
            }))
        }))
    }

    fn row<Msg: 'static>(
        &self,
        block: &RowBlock,
        index: usize,
        shown: Option<Shown>,
        icon: &impl Fn(usize, &TreeRow) -> Option<Element<Msg>>,
        on_input: &Arc<dyn Fn(TreeInput) -> Msg + Send + Sync>,
    ) -> Element<Msg> {
        let Some(row) = self.rows.get(index) else {
            return Element::container(NodeKey::formatted(format_args!("{}-row-{index}", self.key)));
        };
        let at_cursor = self.selected == Some(index);
        let selected = self.chosen.map_or(at_cursor, |chosen| chosen.contains(&row.id));
        let marked = self.chosen.is_some_and(|chosen| {
            at_cursor
                && !(selected && chosen.len() == 1)
                && self.cx.focused().is_some_and(|focused| focused.key == self.key)
        });
        let mut style = colored(Some(color::SURFACE), None);
        style.border = marked.then(|| color::FOCUS_RING.into());
        let key = NodeKey::formatted(format_args!("{}-row-{index}", self.key));
        let mut children = Vec::with_capacity(3);
        children.push(mark(self.cx, key.as_str(), row));
        let gap = self.cx.space(Space::Xs);
        let mut before_label = self.marks().at(row.depth) + MARK;
        children.extend(icon(index, row).map(|icon| {
            icon.map_node(|mut node| {
                node.layout.shrink = 0.0;
                before_label += gap;
                if let Dimension::Px(width) = node.layout.size.width {
                    before_label += width;
                }
                match self.cx.direction() {
                    WritingDirection::Ltr => node.layout.margin.right += gap,
                    WritingDirection::Rtl => node.layout.margin.left += gap,
                }
                node
            })
        }));
        // One line: a long name wrapping would spill out of the row's fixed height.
        children.push(self.label(&NodeKey::joined(key.as_str(), "-label"), &row.label, before_label));
        let (left, right) = sides(self.cx, self.marks().at(row.depth), 0.0);
        let element = Element::new(key, Role::TreeItem)
            .named(row.label.clone())
            .state(State {
                selected,
                current: at_cursor && self.chosen.is_some(),
                expanded: row.has_children.then_some(row.expanded),
                extent: Some(Box::new(Extent::Level(row.depth))),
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
                direction: self.cx.row_direction(),
                padding: Edges {
                    left,
                    right,
                    ..Edges::default()
                },
                align_items: Align::Center,
                overflow_x: Overflow::Clip,
                overflow_y: Overflow::Clip,
                ..LayoutStyle::default()
            })
            .style(match shown {
                Some(shown) => style.shown_as(shown),
                None => style,
            })
            .with_children(children);
        if row.has_children && !row.expanded && !self.disabled {
            element.on_drag_rest(on_input(TreeInput::Toggle(index)))
        } else {
            element
        }
    }
    /// The label of a row, with a hint of the whole when the tree is too narrow for it.
    fn label<Msg>(&self, key: &NodeKey, text: &str, before: f32) -> Element<Msg> {
        let label = Element::text(key.clone(), text.to_owned()).ellipsis();
        let room = self
            .cx
            .viewport(&self.key)
            .map(|laid| laid.width - 2.0 * BORDER_WIDTH - before);
        let width = self.cx.text_width(text, typography::BODY);
        if room.zip(width).is_some_and(|(room, width)| width > room) {
            with_tooltip(self.cx, key.as_str(), label, text)
        } else {
            label
        }
    }
}
