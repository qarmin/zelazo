use eframe::egui::{self, Align2, Color32, Event, EventFilter, FontId, Key, ImeEvent, Pos2, Rect, ScrollArea, Sense, Stroke, Vec2, pos2, text::CCursor, vec2};
use ropey::Rope;
use std::ops::Range;

const FONT_SIZE: f32 = 13.0;

enum Op {
    Insert { at: usize, text: String },
    Delete { at: usize, text: String },
}

pub struct Custom {
    rope: Rope,
    cursor: usize,
    anchor: usize,
    wanted_col: Option<usize>,
    max_cols: usize,
    undo: Vec<Op>,
    redo: Vec<Op>,
    reveal_cursor: bool,
    viewport_h: f32,
    pub visible_lines: Range<usize>,
}

impl Custom {
    pub fn new(text: &str) -> Self {
        let rope = Rope::from_str(text);
        let max_cols = rope.lines().map(|l| l.len_chars()).max().unwrap_or(0);
        Self { rope, cursor: 0, anchor: 0, wanted_col: None, max_cols, undo: Vec::new(), redo: Vec::new(), reveal_cursor: false, viewport_h: 700.0, visible_lines: 0..0 }
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn place_cursor_middle(&mut self) {
        self.cursor = self.rope.line_to_char(self.rope.len_lines() / 2);
        self.anchor = self.cursor;
        self.reveal_cursor = true;
    }

    fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    fn line_text(&self, line: usize) -> String {
        let mut s = self.rope.line(line).to_string();
        while s.ends_with(['\n', '\r']) {
            s.pop();
        }
        s
    }

    fn line_len_no_eol(&self, line: usize) -> usize {
        self.line_text(line).chars().count()
    }

    fn insert_raw(&mut self, at: usize, text: &str) {
        self.rope.insert(at, text);
        self.max_cols = self.max_cols.max(self.line_len_no_eol(self.rope.char_to_line(at)));
    }

    fn replace_selection(&mut self, text: &str) {
        let sel = self.selection();
        if !sel.is_empty() {
            let removed = self.rope.slice(sel.clone()).to_string();
            self.rope.remove(sel.clone());
            self.undo.push(Op::Delete { at: sel.start, text: removed });
        }
        self.cursor = sel.start;
        if !text.is_empty() {
            match self.undo.last_mut() {
                Some(Op::Insert { at, text: prev }) if *at + prev.chars().count() == self.cursor && sel.is_empty() && !text.contains('\n') => prev.push_str(text),
                _ => self.undo.push(Op::Insert { at: self.cursor, text: text.to_string() }),
            }
            self.insert_raw(self.cursor, text);
            self.cursor += text.chars().count();
        }
        self.anchor = self.cursor;
        self.redo.clear();
        self.wanted_col = None;
        self.reveal_cursor = true;
    }

    fn delete_range(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let removed = self.rope.slice(range.clone()).to_string();
        self.rope.remove(range.clone());
        self.undo.push(Op::Delete { at: range.start, text: removed });
        self.redo.clear();
        self.cursor = range.start;
        self.anchor = self.cursor;
        self.reveal_cursor = true;
    }

    fn apply_inverse(&mut self, op: Op) -> Op {
        match op {
            Op::Insert { at, text } => {
                let n = text.chars().count();
                self.rope.remove(at..at + n);
                self.cursor = at;
                Op::Delete { at, text }
            }
            Op::Delete { at, text } => {
                self.insert_raw(at, &text);
                self.cursor = at + text.chars().count();
                Op::Insert { at, text }
            }
        }
    }

    fn undo(&mut self) {
        if let Some(op) = self.undo.pop() {
            let inv = self.apply_inverse(op);
            self.redo.push(inv);
            self.anchor = self.cursor;
            self.reveal_cursor = true;
        }
    }

    fn redo(&mut self) {
        if let Some(op) = self.redo.pop() {
            let inv = self.apply_inverse(op);
            self.undo.push(inv);
            self.anchor = self.cursor;
            self.reveal_cursor = true;
        }
    }

    fn move_to(&mut self, pos: usize, extend: bool) {
        self.cursor = pos.min(self.rope.len_chars());
        if !extend {
            self.anchor = self.cursor;
        }
        self.reveal_cursor = true;
    }

    fn vertical(&mut self, delta: isize, extend: bool) {
        let line = self.rope.char_to_line(self.cursor);
        let col = self.wanted_col.unwrap_or(self.cursor - self.rope.line_to_char(line));
        let target = (line as isize + delta).clamp(0, self.rope.len_lines() as isize - 1) as usize;
        let pos = self.rope.line_to_char(target) + col.min(self.line_len_no_eol(target));
        self.move_to(pos, extend);
        self.wanted_col = Some(col);
    }

    fn handle_key(&mut self, ctx: &egui::Context, key: Key, mods: egui::Modifiers) {
        let line = self.rope.char_to_line(self.cursor);
        let line_start = self.rope.line_to_char(line);
        let shift = mods.shift;
        let page = (self.viewport_h / 16.0) as isize;
        match key {
            Key::Backspace => {
                let sel = self.selection();
                if sel.is_empty() && self.cursor > 0 {
                    self.delete_range(self.cursor - 1..self.cursor);
                } else {
                    self.replace_selection("");
                }
            }
            Key::Delete => {
                let sel = self.selection();
                if sel.is_empty() && self.cursor < self.rope.len_chars() {
                    self.delete_range(self.cursor..self.cursor + 1);
                } else {
                    self.replace_selection("");
                }
            }
            Key::Enter => self.replace_selection("\n"),
            Key::Tab => self.replace_selection("    "),
            Key::ArrowLeft => self.move_to(if !shift && self.anchor != self.cursor { self.selection().start } else { self.cursor.saturating_sub(1) }, shift),
            Key::ArrowRight => self.move_to(if !shift && self.anchor != self.cursor { self.selection().end } else { self.cursor + 1 }, shift),
            Key::ArrowUp => self.vertical(-1, shift),
            Key::ArrowDown => self.vertical(1, shift),
            Key::PageUp => self.vertical(-page, shift),
            Key::PageDown => self.vertical(page, shift),
            Key::Home if mods.command => self.move_to(0, shift),
            Key::End if mods.command => self.move_to(self.rope.len_chars(), shift),
            Key::Home => self.move_to(line_start, shift),
            Key::End => self.move_to(line_start + self.line_len_no_eol(line), shift),
            Key::A if mods.command => {
                self.anchor = 0;
                self.cursor = self.rope.len_chars();
            }
            Key::Z if mods.command && mods.shift => self.redo(),
            Key::Z if mods.command => self.undo(),
            Key::Y if mods.command => self.redo(),
            _ => {}
        }
        let _ = ctx;
        if !matches!(key, Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown) {
            self.wanted_col = None;
        }
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                Event::Text(t) | Event::Paste(t) | Event::Ime(ImeEvent::Commit(t)) => self.replace_selection(&t),
                Event::Key { key, pressed: true, modifiers, .. } => self.handle_key(ctx, key, modifiers),
                Event::Copy => {
                    let sel = self.selection();
                    if !sel.is_empty() {
                        ctx.copy_text(self.rope.slice(sel).to_string());
                    }
                }
                Event::Cut => {
                    let sel = self.selection();
                    if !sel.is_empty() {
                        ctx.copy_text(self.rope.slice(sel).to_string());
                        self.replace_selection("");
                    }
                }
                _ => {}
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, scroll_f: Option<f32>, force_focus: bool) {
        let font = FontId::monospace(FONT_SIZE);
        let (row_h, char_w) = ui.fonts_mut(|f| (f.row_height(&font).ceil(), f.glyph_width(&font, '0')));
        let n_lines = self.rope.len_lines();
        let gutter = ((n_lines.to_string().len() + 2) as f32 * char_w).ceil();
        let id = ui.scope_id().with("custom-editor");
        let text_color = ui.visuals().text_color();
        let mut area = ScrollArea::both().auto_shrink(false);
        if let Some(f) = scroll_f {
            area = area.vertical_scroll_offset(f * (n_lines as f32 * row_h - self.viewport_h).max(0.0));
        }
        let out = area.show_viewport(ui, |ui, viewport| {
            let size = vec2(gutter + self.max_cols as f32 * char_w + 40.0, n_lines as f32 * row_h);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let resp = ui.interact(rect.intersect(ui.clip_rect()), id, Sense::click_and_drag());
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: true, escape: false }));
            if force_focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            if resp.is_pointer_button_down_on() || resp.clicked() {
                resp.request_focus();
            }
            let first = (viewport.min.y / row_h).floor().max(0.0) as usize;
            let last = ((viewport.max.y / row_h).ceil() as usize + 1).min(n_lines);
            self.visible_lines = first..last;
            let origin = rect.min + vec2(gutter, 0.0);

            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.is_pointer_button_down_on() || resp.dragged()) {
                let rel = p - origin;
                let line = ((rel.y / row_h).floor().max(0.0) as usize).min(n_lines - 1);
                let galley = ui.painter().layout_no_wrap(self.line_text(line), font.clone(), text_color);
                let col = galley.cursor_from_pos(vec2(rel.x, 0.0)).index.0;
                let pos = self.rope.line_to_char(line) + col;
                let extend = resp.dragged() || ui.input(|i| i.modifiers.shift);
                self.move_to(pos, extend);
                self.reveal_cursor = false;
                self.wanted_col = None;
            }
            if ui.memory(|m| m.has_focus(id)) {
                self.handle_events(ui.ctx());
            }

            let painter = ui.painter_at(ui.clip_rect());
            let gutter_color = Color32::from_gray(120);
            let sel = self.selection();
            let (cur_line, cur_col) = {
                let l = self.rope.char_to_line(self.cursor);
                (l, self.cursor - self.rope.line_to_char(l))
            };
            let mut cursor_rect = None;
            for line in first..last {
                let y = rect.min.y + line as f32 * row_h;
                painter.text(pos2(rect.min.x + gutter - char_w, y), Align2::RIGHT_TOP, (line + 1).to_string(), font.clone(), gutter_color);
                let galley = painter.layout_no_wrap(self.line_text(line), font.clone(), text_color);
                let line_start = self.rope.line_to_char(line);
                let line_end = line_start + self.rope.line(line).len_chars();
                if !sel.is_empty() && sel.start < line_end && sel.end > line_start {
                    let a = sel.start.max(line_start) - line_start;
                    let b = sel.end.min(line_end) - line_start;
                    let x0 = galley.pos_from_cursor(CCursor::new(a)).min.x;
                    let x1 = if sel.end >= line_end { galley.size().x + char_w } else { galley.pos_from_cursor(CCursor::new(b)).min.x };
                    painter.rect_filled(Rect::from_min_max(pos2(origin.x + x0, y), pos2(origin.x + x1, y + row_h)), 0.0, ui.visuals().selection.bg_fill);
                }
                if line == cur_line {
                    let x = galley.pos_from_cursor(CCursor::new(cur_col.min(galley.text().chars().count()))).min.x;
                    cursor_rect = Some(Rect::from_min_size(pos2(origin.x + x, y), vec2(2.0, row_h)));
                }
                painter.galley(Pos2::new(origin.x, y), galley, text_color);
            }
            if let Some(r) = cursor_rect {
                if ui.memory(|m| m.has_focus(id)) {
                    painter.rect_stroke(r, 0.0, Stroke::new(1.5, text_color), egui::StrokeKind::Inside);
                }
            }
            if self.reveal_cursor {
                self.reveal_cursor = false;
                let y = rect.min.y + cur_line as f32 * row_h;
                ui.scroll_to_rect(Rect::from_min_size(pos2(origin.x, y), Vec2::new(char_w * 4.0, row_h)).expand2(vec2(char_w * 8.0, row_h)), None);
            }
        });
        self.viewport_h = out.inner_rect.height();
    }
}
