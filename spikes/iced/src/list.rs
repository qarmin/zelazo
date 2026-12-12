use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Renderer as _, Text};
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget};
use iced::{Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, font, mouse};
use spike_common::data::row;

pub const ROW_H: f32 = 28.0;
pub const HEAD_H: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Col {
    Index,
    Name,
    Value,
    Status,
    Progress,
}

const COLS: [(Col, &str, f32); 4] = [(Col::Index, "#", 90.0), (Col::Name, "Name", 300.0), (Col::Value, "Value", 140.0), (Col::Status, "Status", 130.0)];

fn col_x(width: f32) -> [(Col, &'static str, f32, f32); 5] {
    let mut x = 0.0;
    let mut out = [(Col::Index, "", 0.0, 0.0); 5];
    for (i, (c, t, w)) in COLS.iter().enumerate() {
        out[i] = (*c, *t, x, *w);
        x += w;
    }
    out[4] = (Col::Progress, "Progress", x, (width - x).max(100.0));
    out
}

pub struct VirtualList<'a, M> {
    pub len: usize,
    pub map: Option<&'a [u32]>,
    pub offset: f32,
    pub selected: Option<usize>,
    pub sort: Option<(Col, bool)>,
    pub on_wheel: Box<dyn Fn(f32) -> M + 'a>,
    pub on_select: Box<dyn Fn(usize) -> M + 'a>,
    pub on_sort: Box<dyn Fn(Col) -> M + 'a>,
}

impl<'a, M: 'a> From<VirtualList<'a, M>> for Element<'a, M> {
    fn from(v: VirtualList<'a, M>) -> Self {
        Element::new(v)
    }
}

impl<M> VirtualList<'_, M> {
    fn row_id(&self, display: usize) -> usize {
        self.map.map_or(display, |m| m[display] as usize)
    }
}

fn cell(r: &mut Renderer, s: String, x: f32, y: f32, w: f32, align: text::Alignment, color: Color, font: Font) {
    // fill_text anchors right/center aligned text at `position`, not at the bounds' left edge
    let anchor = match align {
        text::Alignment::Right => w,
        text::Alignment::Center => w / 2.0,
        _ => 0.0,
    };
    r.fill_text(
        Text {
            content: s,
            bounds: Size::new(w, ROW_H),
            size: Pixels(14.0),
            line_height: text::LineHeight::Absolute(Pixels(ROW_H)),
            font,
            align_x: align,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::None,
        },
        Point::new(x + anchor, y),
        color,
        // a tight clip keeps tiny-skia from rebuilding its full-surface clip mask once per text per damage rect
        Rectangle { x, y, width: w, height: ROW_H },
    );
}

fn rect(r: &mut Renderer, bounds: Rectangle, color: Color, radius: f32) {
    r.fill_quad(Quad { bounds, border: Border { radius: radius.into(), ..Border::default() }, ..Quad::default() }, color);
}

impl<M> Widget<M, Theme, Renderer> for VirtualList<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * ROW_H * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                shell.publish((self.on_wheel)(-dy));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_in(bounds) {
                    if p.y < HEAD_H {
                        let hit = col_x(bounds.width).iter().find(|(_, _, x, w)| p.x >= *x && p.x < x + w).map(|c| c.0);
                        if let Some(c) = hit {
                            shell.publish((self.on_sort)(c));
                        }
                    } else {
                        let d = ((p.y - HEAD_H + self.offset) / ROW_H) as usize;
                        if d < self.len {
                            shell.publish((self.on_select)(d));
                        }
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn draw(&self, _tree: &Tree, r: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let b = layout.bounds();
        let pal = theme.palette();
        let cols = col_x(b.width);
        rect(r, Rectangle { height: HEAD_H, ..b }, Color { a: 0.15, ..pal.text }, 0.0);
        let bold = Font { weight: font::Weight::Bold, ..crate::SANS };
        for (c, title, x, w) in cols {
            let arrow = match self.sort {
                Some((sc, asc)) if sc == c => if asc { " ^" } else { " v" },
                _ => "",
            };
            let align = if c == Col::Value { text::Alignment::Right } else { text::Alignment::Left };
            cell(r, format!("{title}{arrow}"), b.x + x + 8.0, b.y + 2.0, w - 16.0, align, pal.text, bold);
        }
        let body = Rectangle { y: b.y + HEAD_H, height: (b.height - HEAD_H).max(0.0), ..b };
        r.with_layer(body, |r| {
            let first = (self.offset / ROW_H) as usize;
            let last = (first + (body.height / ROW_H) as usize + 2).min(self.len);
            for d in first..last {
                let y = body.y + d as f32 * ROW_H - self.offset;
                let rw = row(self.row_id(d));
                let bg = if self.selected == Some(rw.id) {
                    Color { a: 0.35, ..pal.primary }
                } else if d % 2 == 1 {
                    Color { a: 0.05, ..pal.text }
                } else {
                    Color::TRANSPARENT
                };
                rect(r, Rectangle { x: b.x, y, width: b.width, height: ROW_H }, bg, 0.0);
                let left = text::Alignment::Left;
                cell(r, rw.id.to_string(), b.x + cols[0].2 + 8.0, y, cols[0].3 - 16.0, left, pal.text, crate::SANS);
                cell(r, rw.name, b.x + cols[1].2 + 8.0, y, cols[1].3 - 16.0, left, pal.text, crate::SANS);
                cell(r, format!("{:.2}", rw.value), b.x + cols[2].2 + 8.0, y, cols[2].3 - 16.0, text::Alignment::Right, pal.text, crate::SANS);
                let [cr, cg, cb] = rw.status.rgb();
                let chip = Rectangle { x: b.x + cols[3].2 + 8.0, y: y + 4.0, width: 70.0, height: ROW_H - 8.0 };
                rect(r, chip, Color::from_rgb8(cr, cg, cb), 8.0);
                cell(r, rw.status.label().into(), chip.x, y, chip.width, text::Alignment::Center, Color::WHITE, crate::SANS);
                let track = Rectangle { x: b.x + cols[4].2 + 8.0, y: y + 9.0, width: cols[4].3 - 24.0, height: ROW_H - 18.0 };
                rect(r, track, Color { a: 0.2, ..pal.text }, 4.0);
                rect(r, Rectangle { width: track.width * rw.progress, ..track }, pal.success, 4.0);
            }
            let content_h = self.len as f32 * ROW_H;
            if content_h > body.height {
                let thumb_h = (body.height * body.height / content_h).max(24.0);
                let ty = body.y + self.offset / (content_h - body.height) * (body.height - thumb_h);
                rect(r, Rectangle { x: b.x + b.width - 8.0, y: ty, width: 6.0, height: thumb_h }, Color { a: 0.5, ..pal.text }, 3.0);
            }
        });
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if cursor.position_in(layout.bounds()).is_some_and(|p| p.y < HEAD_H) { mouse::Interaction::Pointer } else { mouse::Interaction::None }
    }
}
