use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Renderer as _, Text};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, overlay};
use iced::{Border, Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector, alignment, mouse, window};
use spike_common::Recorder;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

static REC: Mutex<Option<Recorder>> = Mutex::new(None);
static STATS: Mutex<Stats> = Mutex::new(Stats::new());

pub struct Stats {
    history: VecDeque<f32>,
    pub draws: u64,
    pub view_ns: u128,
    pub views: u64,
    pub layout_ns: u128,
    pub layouts: u64,
    pub first_draw_secs: Option<f64>,
    redraw_marks: VecDeque<Instant>,
    nodes: usize,
    begin: Option<Instant>,
}

impl Stats {
    const fn new() -> Self {
        Self {
            history: VecDeque::new(),
            draws: 0,
            view_ns: 0,
            views: 0,
            layout_ns: 0,
            layouts: 0,
            first_draw_secs: None,
            redraw_marks: VecDeque::new(),
            nodes: 0,
            begin: None,
        }
    }
}

pub fn install(rec: Recorder) {
    *REC.lock().expect("rec lock") = Some(rec);
}

pub fn rec<R>(f: impl FnOnce(&mut Recorder) -> R) -> Option<R> {
    REC.lock().expect("rec lock").as_mut().map(f)
}

pub fn stats<R>(f: impl FnOnce(&mut Stats) -> R) -> R {
    f(&mut STATS.lock().expect("stats lock"))
}

pub fn time_view<R>(f: impl FnOnce() -> R) -> R {
    let t = Instant::now();
    let r = f();
    let ns = t.elapsed().as_nanos();
    stats(|s| {
        s.view_ns += ns;
        s.views += 1;
    });
    r
}

pub struct Probe<'a, M> {
    content: Element<'a, M>,
    overlay: bool,
}

pub fn probe<'a, M: 'a>(content: impl Into<Element<'a, M>>, overlay: bool) -> Element<'a, M> {
    Element::new(Probe { content: content.into(), overlay })
}

impl<M> Widget<M, Theme, Renderer> for Probe<'_, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let t = Instant::now();
        let node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let ns = t.elapsed().as_nanos();
        stats(|s| {
            s.layout_ns += ns;
            s.layouts += 1;
        });
        node
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            rec(Recorder::frame_begin);
            stats(|s| s.begin = Some(Instant::now()));
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        let now = Instant::now();
        let secs = rec(|r| {
            r.frame_end();
            r.elapsed_secs()
        });
        stats(|s| {
            s.draws += 1;
            s.first_draw_secs.get_or_insert(secs.unwrap_or(0.0));
            if let Some(b) = s.begin.take() {
                s.history.push_back(now.duration_since(b).as_secs_f32() * 1e3);
                if s.history.len() > 120 {
                    s.history.pop_front();
                }
            }
            s.redraw_marks.push_back(now);
            while s.redraw_marks.front().is_some_and(|t| now.duration_since(*t).as_secs_f32() > 1.0) {
                s.redraw_marks.pop_front();
            }
        });
        if self.overlay {
            draw_overlay(renderer, layout, cursor, viewport);
        }
    }
}

fn count_nodes(l: Layout<'_>) -> usize {
    1 + l.children().map(count_nodes).sum::<usize>()
}

fn outline(renderer: &mut Renderer, l: Layout<'_>, depth: usize) {
    let b = l.bounds();
    let hue = (depth as f32 * 0.17).fract();
    let color = Color::from_rgba(0.4 + 0.6 * hue, 1.0 - 0.7 * hue, 0.5, 0.55);
    renderer.fill_quad(
        Quad { bounds: b, border: Border { color, width: 1.0, radius: 0.0.into() }, ..Quad::default() },
        Color::TRANSPARENT,
    );
    for c in l.children() {
        outline(renderer, c, depth + 1);
    }
}

fn deepest_at(l: Layout<'_>, p: Point, depth: usize) -> Option<(Rectangle, usize)> {
    if !l.bounds().contains(p) {
        return None;
    }
    l.children().find_map(|c| deepest_at(c, p, depth + 1)).or(Some((l.bounds(), depth)))
}

fn label(renderer: &mut Renderer, s: String, at: Point, clip: Rectangle) {
    renderer.fill_text(
        Text {
            content: s,
            bounds: Size::new(clip.width, 14.0),
            size: Pixels(11.0),
            line_height: text::LineHeight::Absolute(Pixels(13.0)),
            font: crate::MONO,
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::None,
        },
        at,
        Color::WHITE,
        Rectangle { x: at.x, y: at.y, width: clip.width - 12.0, height: 14.0 },
    );
}

fn draw_overlay(renderer: &mut Renderer, root: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
    let nodes = count_nodes(root);
    let (hist, draws, per_sec, view_avg, layout_avg) = stats(|s| {
        s.nodes = nodes;
        (
            s.history.clone(),
            s.draws,
            s.redraw_marks.len(),
            s.view_ns as f64 / s.views.max(1) as f64 / 1e6,
            s.layout_ns as f64 / s.layouts.max(1) as f64 / 1e6,
        )
    });
    let panel = Rectangle { x: viewport.width - 380.0, y: 8.0, width: 372.0, height: 140.0 };
    renderer.with_layer(*viewport, |r| {
        outline(r, root, 0);
        r.fill_quad(Quad { bounds: panel, ..Quad::default() }, Color::from_rgba(0.0, 0.0, 0.0, 0.8));
        let avg = hist.iter().sum::<f32>() / hist.len().max(1) as f32;
        let max = hist.iter().copied().fold(0.0, f32::max);
        let last = hist.back().copied().unwrap_or(0.0);
        label(r, format!("frame cpu ms last {last:.2} avg {avg:.2} max {max:.2}"), Point::new(panel.x + 6.0, panel.y + 4.0), panel);
        label(r, format!("draws {draws}  redraws/s {per_sec}  layout nodes {nodes}"), Point::new(panel.x + 6.0, panel.y + 19.0), panel);
        label(r, format!("avg view {view_avg:.3} ms  avg layout {layout_avg:.3} ms"), Point::new(panel.x + 6.0, panel.y + 34.0), panel);
        if let Some(p) = cursor.position() {
            let hit = deepest_at(root, p, 0).map_or("none".into(), |(b, d)| format!("{:.0},{:.0} {:.0}x{:.0} depth {d}", b.x, b.y, b.width, b.height));
            label(r, format!("hit: {hit}"), Point::new(panel.x + 6.0, panel.y + 49.0), panel);
        }
        let graph = Rectangle { x: panel.x + 6.0, y: panel.y + 66.0, width: 360.0, height: 68.0 };
        let scale = graph.height / 33.4;
        for (i, ms) in hist.iter().enumerate() {
            let h = (ms * scale).min(graph.height);
            let color = if *ms > 16.7 { Color::from_rgb(0.9, 0.3, 0.3) } else { Color::from_rgb(0.3, 0.8, 0.4) };
            r.fill_quad(Quad { bounds: Rectangle { x: graph.x + i as f32 * 3.0, y: graph.y + graph.height - h, width: 2.0, height: h }, ..Quad::default() }, color);
        }
        r.fill_quad(Quad { bounds: Rectangle { x: graph.x, y: graph.y + graph.height - 16.7 * scale, width: graph.width, height: 1.0 }, ..Quad::default() }, Color::from_rgb(1.0, 1.0, 0.0));
    });
}
