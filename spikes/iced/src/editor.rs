//! A virtualized plain-text editor widget: lines live in a Vec<String>, only visible lines are laid out and drawn.
use iced::advanced::clipboard::Kind;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Renderer as _, Text};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget};
use iced::keyboard::{self, Key, key::Named};
use iced::advanced::input_method::InputMethod;
use iced::{Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};

pub const LINE_H: f32 = 18.0;
pub const FONT_PX: f32 = 14.0;
pub const CHAR_W: f32 = 8.4;
const GUTTER: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Debug)]
enum Op {
    Ins(Pos, String),
    Del(Pos, String),
}

#[derive(Default)]
pub struct Doc {
    pub lines: Vec<String>,
    pub cursor: Pos,
    pub anchor: Option<Pos>,
    undo: Vec<Op>,
    redo: Vec<Op>,
}

fn byte_of(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

impl Doc {
    pub fn new(text: &str) -> Self {
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        Self { lines, ..Self::default() }
    }

    fn line_len(&self, l: usize) -> usize {
        self.lines[l].chars().count()
    }

    fn clamp(&self, mut p: Pos) -> Pos {
        p.line = p.line.min(self.lines.len() - 1);
        p.col = p.col.min(self.line_len(p.line));
        p
    }

    fn raw_insert(&mut self, at: Pos, s: &str) -> Pos {
        let split = byte_of(&self.lines[at.line], at.col);
        let tail = self.lines[at.line].split_off(split);
        let mut parts = s.split('\n');
        self.lines[at.line].push_str(parts.next().unwrap_or(""));
        let mut end = at;
        end.col += s.split('\n').next().map_or(0, |p| p.chars().count());
        let rest: Vec<&str> = parts.collect();
        for (k, part) in rest.iter().enumerate() {
            end = Pos { line: at.line + k + 1, col: part.chars().count() };
            self.lines.insert(end.line, (*part).to_owned());
        }
        self.lines[end.line].push_str(&tail);
        end
    }

    fn raw_delete(&mut self, a: Pos, b: Pos) -> String {
        let (ba, bb) = (byte_of(&self.lines[a.line], a.col), byte_of(&self.lines[b.line], b.col));
        if a.line == b.line {
            return self.lines[a.line].drain(ba..bb).collect();
        }
        let mut removed = self.lines[a.line].split_off(ba);
        let tail = self.lines[b.line][bb..].to_owned();
        let middle: Vec<String> = self.lines.drain(a.line + 1..=b.line).collect();
        for (k, l) in middle.iter().enumerate() {
            removed.push('\n');
            removed.push_str(if k + 1 == middle.len() { &l[..bb] } else { l });
        }
        self.lines[a.line].push_str(&tail);
        removed
    }

    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.anchor.filter(|a| *a != self.cursor).map(|a| if a < self.cursor { (a, self.cursor) } else { (self.cursor, a) })
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        if a.line == b.line {
            return Some(self.lines[a.line].chars().skip(a.col).take(b.col - a.col).collect());
        }
        let mut s: String = self.lines[a.line].chars().skip(a.col).collect();
        for l in a.line + 1..b.line {
            s.push('\n');
            s.push_str(&self.lines[l]);
        }
        s.push('\n');
        s.extend(self.lines[b.line].chars().take(b.col));
        Some(s)
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else { return false };
        let removed = self.raw_delete(a, b);
        self.undo.push(Op::Del(a, removed));
        self.cursor = a;
        self.anchor = None;
        true
    }

    pub fn insert(&mut self, s: &str) {
        self.delete_selection();
        let at = self.cursor;
        self.cursor = self.raw_insert(at, s);
        self.undo.push(Op::Ins(at, s.to_owned()));
        self.redo.clear();
        self.anchor = None;
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let c = self.cursor;
        let from = if c.col > 0 { Pos { col: c.col - 1, ..c } } else if c.line > 0 { Pos { line: c.line - 1, col: self.line_len(c.line - 1) } } else { return };
        let removed = self.raw_delete(from, c);
        self.undo.push(Op::Del(from, removed));
        self.cursor = from;
    }

    pub fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let c = self.cursor;
        let to = if c.col < self.line_len(c.line) { Pos { col: c.col + 1, ..c } } else if c.line + 1 < self.lines.len() { Pos { line: c.line + 1, col: 0 } } else { return };
        let removed = self.raw_delete(c, to);
        self.undo.push(Op::Del(c, removed));
    }

    pub fn undo(&mut self) {
        let Some(op) = self.undo.pop() else { return };
        self.anchor = None;
        match &op {
            Op::Ins(at, s) => {
                let end = self.end_of(*at, s);
                self.raw_delete(*at, end);
                self.cursor = *at;
            }
            Op::Del(at, s) => self.cursor = self.raw_insert(*at, s),
        }
        self.redo.push(op);
    }

    pub fn redo(&mut self) {
        let Some(op) = self.redo.pop() else { return };
        self.anchor = None;
        match &op {
            Op::Ins(at, s) => self.cursor = self.raw_insert(*at, s),
            Op::Del(at, s) => {
                let end = self.end_of(*at, s);
                self.raw_delete(*at, end);
                self.cursor = *at;
            }
        }
        self.undo.push(op);
    }

    fn end_of(&self, at: Pos, s: &str) -> Pos {
        let n = s.split('\n').count() - 1;
        let last = s.rsplit('\n').next().map_or(0, |p| p.chars().count());
        if n == 0 { Pos { line: at.line, col: at.col + last } } else { Pos { line: at.line + n, col: last } }
    }

    pub fn move_to(&mut self, p: Pos, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = self.clamp(p);
    }

    pub fn step(&mut self, dir: Named, extend: bool) {
        let c = self.cursor;
        let p = match dir {
            Named::ArrowLeft if c.col > 0 => Pos { col: c.col - 1, ..c },
            Named::ArrowLeft if c.line > 0 => Pos { line: c.line - 1, col: usize::MAX },
            Named::ArrowRight if c.col < self.line_len(c.line) => Pos { col: c.col + 1, ..c },
            Named::ArrowRight => Pos { line: c.line + 1, col: 0 },
            Named::ArrowUp => Pos { line: c.line.saturating_sub(1), ..c },
            Named::ArrowDown => Pos { line: c.line + 1, ..c },
            Named::PageUp => Pos { line: c.line.saturating_sub(40), ..c },
            Named::PageDown => Pos { line: c.line + 40, ..c },
            Named::Home => Pos { col: 0, ..c },
            Named::End => Pos { col: usize::MAX, ..c },
            _ => c,
        };
        self.move_to(p, extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(Pos::default());
        self.cursor = Pos { line: self.lines.len() - 1, col: self.line_len(self.lines.len() - 1) };
    }
}

#[derive(Clone, Debug)]
pub enum Ed {
    Insert(String),
    Backspace,
    Delete,
    Step(Named, bool),
    Click(Pos, bool),
    Drag(Pos),
    Wheel(f32),
    Undo,
    Redo,
    SelectAll,
}

impl Ed {
    pub fn apply(self, doc: &mut Doc) {
        match self {
            Ed::Insert(s) => doc.insert(&s),
            Ed::Backspace => doc.backspace(),
            Ed::Delete => doc.delete(),
            Ed::Step(d, e) => doc.step(d, e),
            Ed::Click(p, e) => doc.move_to(p, e),
            Ed::Drag(p) => doc.move_to(p, true),
            Ed::Undo => doc.undo(),
            Ed::Redo => doc.redo(),
            Ed::SelectAll => doc.select_all(),
            Ed::Wheel(_) => {}
        }
    }
}

pub struct CodeEditor<'a, M> {
    pub doc: &'a Doc,
    pub offset: f32,
    pub on_ed: Box<dyn Fn(Ed) -> M + 'a>,
}

#[derive(Default)]
struct State {
    dragging: bool,
}

impl<'a, M: 'a> From<CodeEditor<'a, M>> for Element<'a, M> {
    fn from(e: CodeEditor<'a, M>) -> Self {
        Element::new(e)
    }
}

impl<M> CodeEditor<'_, M> {
    fn pos_at(&self, bounds: Rectangle, p: Point) -> Pos {
        let line = (((p.y - bounds.y + self.offset) / LINE_H).max(0.0) as usize).min(self.doc.lines.len() - 1);
        let col = (((p.x - bounds.x - GUTTER - 6.0) / CHAR_W).round().max(0.0)) as usize;
        Pos { line, col: col.min(self.doc.line_len(line)) }
    }
}

impl<M> Widget<M, Theme, Renderer> for CodeEditor<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        let send = |e: Ed, shell: &mut Shell<'_, M>| {
            shell.publish((self.on_ed)(e));
            shell.capture_event();
        };
        match event {
            Event::Window(iced::window::Event::RedrawRequested(_)) => {
                let c = self.doc.cursor;
                let at = Point::new(bounds.x + GUTTER + 6.0 + c.col as f32 * CHAR_W, bounds.y + c.line as f32 * LINE_H - self.offset);
                shell.request_input_method(&InputMethod::<&str>::Enabled {
                    cursor: Rectangle::new(at, Size::new(1.0, LINE_H)),
                    purpose: iced::advanced::input_method::Purpose::Normal,
                    preedit: None,
                });
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * LINE_H * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                send(Ed::Wheel(-dy), shell);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                state.dragging = true;
                if let Some(p) = cursor.position() {
                    send(Ed::Click(self.pos_at(bounds, p), false), shell);
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => send(Ed::Drag(self.pos_at(bounds, *position)), shell),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => state.dragging = false,
            Event::InputMethod(iced::advanced::input_method::Event::Commit(s)) => send(Ed::Insert(s.clone()), shell),
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) => {
                let ctrl = modifiers.command();
                match key {
                    Key::Named(Named::Backspace) => send(Ed::Backspace, shell),
                    Key::Named(Named::Delete) => send(Ed::Delete, shell),
                    Key::Named(Named::Enter) => send(Ed::Insert("\n".into()), shell),
                    Key::Named(Named::Tab) => send(Ed::Insert("    ".into()), shell),
                    Key::Named(n @ (Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown | Named::Home | Named::End | Named::PageUp | Named::PageDown)) => {
                        send(Ed::Step(*n, modifiers.shift()), shell)
                    }
                    Key::Character(c) if ctrl => match c.as_str() {
                        "z" if modifiers.shift() => send(Ed::Redo, shell),
                        "z" => send(Ed::Undo, shell),
                        "y" => send(Ed::Redo, shell),
                        "a" => send(Ed::SelectAll, shell),
                        "c" | "x" => {
                            if let Some(t) = self.doc.selected_text() {
                                clipboard.write(Kind::Standard, t);
                                if c.as_str() == "x" {
                                    send(Ed::Backspace, shell);
                                }
                            }
                        }
                        "v" => {
                            if let Some(t) = clipboard.read(Kind::Standard) {
                                send(Ed::Insert(t), shell);
                            }
                        }
                        _ => {}
                    },
                    _ if !ctrl => {
                        if let Some(t) = text.as_ref().filter(|t| !t.chars().any(char::is_control)) {
                            send(Ed::Insert(t.to_string()), shell);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn draw(&self, _tree: &Tree, r: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let b = layout.bounds();
        let pal = theme.palette();
        let first = (self.offset / LINE_H) as usize;
        let last = (first + (b.height / LINE_H) as usize + 2).min(self.doc.lines.len());
        let sel = self.doc.selection();
        r.with_layer(b, |r| {
            r.fill_quad(Quad { bounds: Rectangle { width: GUTTER, ..b }, ..Quad::default() }, Color { a: 0.08, ..pal.text });
            for i in first..last {
                let y = b.y + i as f32 * LINE_H - self.offset;
                if let Some((s, e)) = sel.filter(|(s, e)| s.line <= i && i <= e.line) {
                    let c0 = if i == s.line { s.col } else { 0 };
                    let c1 = if i == e.line { e.col } else { self.doc.line_len(i) + 1 };
                    r.fill_quad(
                        Quad { bounds: Rectangle { x: b.x + GUTTER + 6.0 + c0 as f32 * CHAR_W, y, width: (c1 - c0) as f32 * CHAR_W, height: LINE_H }, ..Quad::default() },
                        Color { a: 0.4, ..pal.primary },
                    );
                }
                let mk = |content: String, w: f32, align| Text {
                    content,
                    bounds: Size::new(w, LINE_H),
                    size: Pixels(FONT_PX),
                    line_height: text::LineHeight::Absolute(Pixels(LINE_H)),
                    font: crate::MONO,
                    align_x: align,
                    align_y: alignment::Vertical::Top,
                    shaping: text::Shaping::Basic,
                    wrapping: text::Wrapping::None,
                };
                r.fill_text(mk((i + 1).to_string(), GUTTER - 8.0, text::Alignment::Right), Point::new(b.x + GUTTER - 8.0, y), Color { a: 0.5, ..pal.text }, Rectangle { x: b.x, y, width: GUTTER - 8.0, height: LINE_H });
                r.fill_text(mk(self.doc.lines[i].clone(), 4000.0, text::Alignment::Left), Point::new(b.x + GUTTER + 6.0, y), pal.text, Rectangle { x: b.x + GUTTER + 6.0, y, width: b.width - GUTTER - 6.0, height: LINE_H });
            }
            let c = self.doc.cursor;
            if (first..last).contains(&c.line) {
                let x = b.x + GUTTER + 6.0 + c.col as f32 * CHAR_W;
                r.fill_quad(Quad { bounds: Rectangle { x, y: b.y + c.line as f32 * LINE_H - self.offset, width: 2.0, height: LINE_H }, ..Quad::default() }, pal.text);
            }
        });
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Text } else { mouse::Interaction::None }
    }
}
