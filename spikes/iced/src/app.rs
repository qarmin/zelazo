use crate::editor::{CodeEditor, Doc, Ed, LINE_H, Pos};
use crate::gallery::{G, Gallery};
use crate::list::{Col, ROW_H, VirtualList};
use crate::probe::{self, probe};
use crate::ui_scene::UiState;
use crate::video::{Path, Video};
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Position};
use iced::widget::{column, container, row, text, text_editor as editor_widget, text_input};
use iced::{Element, Length, Size, Subscription, Task, Theme, system, time, window};
use spike_common::data::{self, TYPING_CPS, TYPING_TEXT, row as data_row, scroll_fraction};
use spike_common::{Args, Backend, Recorder, Scenario};
use std::time::{Duration, Instant};

const BODY_H: f32 = 810.0;
const IDLE_AFTER: f64 = 3.0;
const TYPING_SECS: f64 = 3.2;

#[derive(Clone, Debug)]
pub enum Message {
    Done,
    Frame(Instant),
    Poll(Instant),
    Info(system::Information),
    Wheel(f32),
    Select(usize),
    Sort(Col),
    Filter(String),
    Edit(Action),
    Ed(Ed),
    G(G),
    Noop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Load,
    Scroll,
    Typing,
    IdleAfter,
}

struct ListState {
    ids: Option<Vec<u32>>,
    len: usize,
    offset: f32,
    selected: Option<usize>,
    sort: Option<(Col, bool)>,
    filter: String,
}

enum Impl {
    Stock(Content),
    Custom(Doc),
}

struct EditorState {
    backend: Impl,
    offset: f32,
    line: i32,
    typed: usize,
    scroll_start: f64,
    typing_start: f64,
    scroll_end: f64,
}

pub struct App {
    args: Args,
    phase: Phase,
    gallery: Gallery,
    video: Option<Video>,
    list: ListState,
    editor: Option<EditorState>,
    ui: UiState,
}

fn sleep_then(secs: f64, m: Message) -> Task<Message> {
    Task::perform(tokio_sleep(secs), move |_| m.clone())
}

async fn tokio_sleep(secs: f64) {
    tokio::time::sleep(Duration::from_secs_f64(secs)).await;
}

/// iced_wgpu uploads images over 2 MiB on a worker and never shows a 1080p handle replaced every frame (TO_REPORT.md).
pub fn video_path(backend: Backend) -> Path {
    match std::env::var("SPIKE_ICED_VIDEO").as_deref() {
        Ok("shader") => Path::Shader,
        Ok("handle") => Path::Handle,
        _ if backend == Backend::Gpu => Path::Shader,
        _ => Path::Handle,
    }
}

impl App {
    pub fn new(args: Args) -> (Self, Task<Message>) {
        probe::rec(|r| r.set_phase(if args.scenario == Scenario::Editor { "load" } else { "main" }));
        let mut app = Self {
            phase: Phase::Load,
            gallery: Gallery::new(),
            video: None,
            list: ListState { ids: None, len: args.rows, offset: 0.0, selected: None, sort: None, filter: String::new() },
            editor: None,
            ui: UiState::new(args.count),
            args,
        };
        let secs = app.args.duration.as_secs_f64();
        let mut tasks = vec![system::information().map(Message::Info)];
        match app.args.scenario {
            Scenario::Video => {
                let path = video_path(app.args.backend);
                probe::rec(|r| r.note("video_path", if path == Path::Shader { "shader widget, persistent wgpu texture" } else { "image::Handle per frame" }));
                app.video = Some(Video::new(&app.args, path));
                tasks.push(sleep_then(secs, Message::Done));
            }
            Scenario::List => {
                app.phase = Phase::Scroll;
                probe::rec(|r| r.set_phase("scroll"));
            }
            Scenario::Editor => {
                let text = data::text(app.args.text_bytes);
                let t = Instant::now();
                let custom = std::env::var("SPIKE_ICED_EDITOR").as_deref() != Ok("stock");
                let backend = if custom { Impl::Custom(Doc::new(&text)) } else { Impl::Stock(Content::with_text(&text)) };
                let mut e = EditorState { backend, offset: 0.0, line: 0, typed: 0, scroll_start: 0.0, typing_start: 0.0, scroll_end: 0.0 };
                probe::rec(|r| {
                    r.note("editor_impl", if custom { "custom virtualized widget (src/editor.rs)" } else { "stock text_editor" });
                    r.note("content_build_ms", format!("{:.1}", t.elapsed().as_secs_f64() * 1e3));
                    r.note("editor_lines", e.line_count());
                });
                e.offset = 0.0;
                app.editor = Some(e);
            }
            Scenario::Idle | Scenario::Widgets | Scenario::Ui => tasks.push(sleep_then(secs, Message::Done)),
        }
        tasks.push(sleep_then(secs * 3.0 + 40.0, Message::Done));
        (app, Task::batch(tasks))
    }

    fn elapsed() -> f64 {
        probe::rec(|r| r.elapsed_secs()).unwrap_or(0.0)
    }

    fn enter_idle_after(&mut self) -> Task<Message> {
        self.phase = Phase::IdleAfter;
        probe::rec(|r| r.set_phase("idle_after"));
        sleep_then(IDLE_AFTER, Message::Done)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Done => return self.finish(),
            Message::Info(i) => probe::rec(|r| {
                r.note("backend", format!("{} on {}", i.graphics_backend, i.graphics_adapter));
                r.note("cpu", i.cpu_brand);
            })
            .unwrap_or(()),
            Message::Poll(_) => {
                if let Some(v) = &mut self.video {
                    v.poll();
                }
            }
            Message::Frame(_) => return self.on_frame(),
            Message::Wheel(dy) => {
                self.list.offset = (self.list.offset + dy).clamp(0.0, self.max_offset());
            }
            Message::Select(d) => {
                self.list.selected = Some(self.list.ids.as_ref().map_or(d, |m| m[d] as usize));
            }
            Message::Sort(c) => {
                let asc = !matches!(self.list.sort, Some((sc, true)) if sc == c);
                self.sort(c, asc);
            }
            Message::Filter(f) => {
                self.list.filter = f;
                self.rebuild();
            }
            Message::Edit(a) => {
                if let Some(EditorState { backend: Impl::Stock(c), .. }) = &mut self.editor {
                    c.perform(a);
                }
            }
            Message::Ed(ed) => {
                if let Some(e) = &mut self.editor {
                    e.custom_edit(ed);
                }
            }
            Message::G(g) => self.gallery.update(g),
            Message::Noop => {}
        }
        Task::none()
    }

    fn max_offset(&self) -> f32 {
        (self.list.len as f32 * ROW_H - BODY_H).max(0.0)
    }

    fn rebuild(&mut self) {
        let f = self.list.filter.clone();
        let mut ids: Vec<u32> = if f.is_empty() { (0..self.args.rows as u32).collect() } else { (0..self.args.rows as u32).filter(|&i| data_row(i as usize).name.contains(&f)).collect() };
        if let Some((c, asc)) = self.list.sort {
            let key = |i: u32| -> f64 {
                let r = data_row(i as usize);
                match c {
                    Col::Index => i as f64,
                    Col::Name => r.name.bytes().rev().take(4).fold(0.0, |a, b| a * 256.0 + b as f64),
                    Col::Value => r.value,
                    Col::Status => r.status as u8 as f64,
                    Col::Progress => r.progress as f64,
                }
            };
            let mut keyed: Vec<(f64, u32)> = ids.iter().map(|&i| (key(i), i)).collect();
            keyed.sort_by(|a, b| if asc { a.0.total_cmp(&b.0) } else { b.0.total_cmp(&a.0) });
            ids = keyed.into_iter().map(|k| k.1).collect();
        }
        self.list.len = ids.len();
        self.list.ids = if self.list.filter.is_empty() && self.list.sort.is_none() { None } else { Some(ids) };
        self.list.offset = self.list.offset.min(self.max_offset());
    }

    fn sort(&mut self, c: Col, asc: bool) {
        self.list.sort = Some((c, asc));
        self.rebuild();
    }

    fn on_frame(&mut self) -> Task<Message> {
        let t = Self::elapsed();
        let total = self.args.duration.as_secs_f64();
        match self.args.scenario {
            Scenario::List if self.phase == Phase::Scroll => {
                if t < total - IDLE_AFTER {
                    self.list.offset = (scroll_fraction(t) as f32 * self.max_offset()).min(self.max_offset());
                } else {
                    let t1 = Instant::now();
                    self.list.filter = "00ab".into();
                    self.rebuild();
                    let filter_ms = t1.elapsed().as_secs_f64() * 1e3;
                    let t2 = Instant::now();
                    self.list.filter.clear();
                    self.sort(Col::Value, false);
                    let sort_ms = t2.elapsed().as_secs_f64() * 1e3;
                    probe::rec(|r| {
                        r.note("filter_1m_ms", format!("{filter_ms:.0}"));
                        r.note("sort_value_1m_ms", format!("{sort_ms:.0}"));
                    });
                    return self.enter_idle_after();
                }
            }
            Scenario::Editor => return self.editor_frame(t, total),
            Scenario::Ui => {
                self.ui.frame += 1;
                let page = spike_common::page_at(self.args.ui_mode, t);
                let switched = self.args.ui_mode == spike_common::UiMode::Switch && page != self.ui.page;
                self.ui.page = page;
                probe::rec(|r| r.set_phase(if switched { "after_switch" } else { "steady" }));
            }
            _ => {}
        }
        Task::none()
    }

    fn editor_frame(&mut self, t: f64, total: f64) -> Task<Message> {
        let Some(e) = &mut self.editor else { return Task::none() };
        match self.phase {
            Phase::Load => {
                let first = probe::stats(|s| s.first_draw_secs).unwrap_or(t);
                probe::rec(|r| {
                    r.note("load_ms", format!("{:.0}", first * 1e3));
                    r.set_phase("scroll");
                });
                e.scroll_start = t;
                e.scroll_end = (total - IDLE_AFTER - TYPING_SECS).max(t + 2.0);
                self.phase = Phase::Scroll;
            }
            Phase::Scroll => {
                if t < e.scroll_end {
                    e.scroll_to(scroll_fraction(t - e.scroll_start));
                } else {
                    e.goto_middle();
                    e.typing_start = t;
                    probe::rec(|r| r.set_phase("typing"));
                    self.phase = Phase::Typing;
                }
            }
            Phase::Typing => {
                let want = (((t - e.typing_start) * TYPING_CPS) as usize).min(TYPING_TEXT.chars().count());
                for c in TYPING_TEXT.chars().skip(e.typed).take(want.saturating_sub(e.typed)) {
                    e.type_char(c);
                }
                e.typed = want;
                if t - e.typing_start > TYPING_SECS {
                    return self.enter_idle_after();
                }
            }
            Phase::IdleAfter => {}
        }
        Task::none()
    }

    fn finish(&mut self) -> Task<Message> {
        let produced = self.video.as_ref().map(Video::produced).unwrap_or_default();
        let (draws, view_ms, layout_ms, views, layouts) = probe::stats(|s| (s.draws, s.view_ns as f64 / s.views.max(1) as f64 / 1e6, s.layout_ns as f64 / s.layouts.max(1) as f64 / 1e6, s.views, s.layouts));
        let out = self.args.out.clone();
        let backend = match self.args.backend {
            Backend::Cpu => "forced tiny-skia via ICED_BACKEND=tiny-skia",
            Backend::Gpu => "forced wgpu via ICED_BACKEND=wgpu",
            Backend::Auto => "iced default (wgpu first, tiny-skia fallback)",
        };
        let json = probe::rec(|r| {
            r.note("backend_request", backend);
            r.note("frame_cpu_covers", "Probe root widget: RedrawRequested dispatch (widget update) + widget draw() = draw-command recording into iced layers; excludes view() build, layout, GPU/raster submit and present (tiny-skia rasterisation happens in the compositor present step); see frame_interval_ms in continuously redrawing phases for the full cost");
            r.note("draws_total", draws);
            r.note("view_ms_mean", format!("{view_ms:.4}"));
            r.note("view_calls", views);
            r.note("layout_ms_mean", format!("{layout_ms:.4}"));
            r.note("layout_calls", layouts);
            if let Some(p) = &out {
                if let Err(e) = r.write(p, &produced) {
                    eprintln!("write failed: {e}");
                }
            }
            r.finish_json(&produced)
        });
        if out.is_none() {
            println!("{}", json.unwrap_or_default());
        }
        iced::exit()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        match self.args.scenario {
            Scenario::Video => time::every(Duration::from_secs_f64(1.0 / (self.args.fps as f64 * 2.0))).map(Message::Poll),
            Scenario::List | Scenario::Editor if self.phase != Phase::IdleAfter => window::frames().map(Message::Frame),
            Scenario::Ui => window::frames().map(Message::Frame),
            _ => Subscription::none(),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        probe::time_view(|| {
            let body: Element<'_, Message> = match self.args.scenario {
                Scenario::Idle => self.gallery.idle_view(),
                Scenario::Widgets => self.gallery.widgets_view(),
                Scenario::Video => self.video.as_ref().map(Video::view).unwrap_or_else(|| text("no video").into()),
                Scenario::List => self.list_view(),
                Scenario::Editor => self.editor_view(),
                Scenario::Ui => self.ui.view(&self.args, Self::elapsed()),
            };
            probe(container(body).width(Length::Fill).height(Length::Fill), self.args.debug_overlay)
        })
    }

    fn list_view(&self) -> Element<'_, Message> {
        let l = &self.list;
        let sort = l.sort.map_or(String::new(), |(c, a)| format!("sorted by {c:?} {}", if a { "asc" } else { "desc" }));
        column![
            row![
                text_input("filter name (substring)", &l.filter).on_input(Message::Filter).width(300),
                text(format!("{} rows  {}  selected {:?}", l.len, sort, l.selected)),
            ]
            .spacing(16)
            .padding(8),
            VirtualList {
                len: l.len,
                map: l.ids.as_deref(),
                offset: l.offset,
                selected: l.selected,
                sort: l.sort,
                on_wheel: Box::new(Message::Wheel),
                on_select: Box::new(Message::Select),
                on_sort: Box::new(Message::Sort),
            },
        ]
        .into()
    }

    fn editor_view(&self) -> Element<'_, Message> {
        let Some(e) = &self.editor else { return text("no editor").into() };
        match &e.backend {
            Impl::Stock(content) => {
                let c = content.cursor();
                column![
                    editor_widget(content).on_action(Message::Edit).font(crate::MONO).wrapping(text::Wrapping::None).height(Length::Fill),
                    text(format!("stock text_editor  lines {}  cursor {}:{}", content.line_count(), c.position.line + 1, c.position.column + 1)).size(13),
                ]
                .into()
            }
            Impl::Custom(doc) => column![
                CodeEditor { doc, offset: e.offset, on_ed: Box::new(Message::Ed) },
                text(format!("custom editor  lines {}  cursor {}:{}", doc.lines.len(), doc.cursor.line + 1, doc.cursor.col + 1)).size(13),
            ]
            .into(),
        }
    }
}

impl EditorState {
    fn line_count(&self) -> usize {
        match &self.backend {
            Impl::Stock(c) => c.line_count(),
            Impl::Custom(d) => d.lines.len(),
        }
    }

    fn scroll_to(&mut self, fraction: f64) {
        let lines = self.line_count();
        match &mut self.backend {
            Impl::Stock(c) => {
                let target = (fraction * (lines as f64 - 40.0).max(0.0)) as i32;
                if target != self.line {
                    c.perform(Action::Scroll { lines: target - self.line });
                    self.line = target;
                }
            }
            Impl::Custom(_) => self.offset = (fraction * (lines as f64 * LINE_H as f64 - 850.0).max(0.0)) as f32,
        }
    }

    fn goto_middle(&mut self) {
        let mid = self.line_count() / 2;
        match &mut self.backend {
            Impl::Stock(c) => c.move_to(Cursor { position: Position { line: mid, column: 0 }, selection: None }),
            Impl::Custom(d) => {
                d.move_to(Pos { line: mid, col: 0 }, false);
                self.offset = (mid as f32 * LINE_H - 400.0).max(0.0);
            }
        }
    }

    fn type_char(&mut self, ch: char) {
        match &mut self.backend {
            Impl::Stock(c) => c.perform(Action::Edit(Edit::Insert(ch))),
            Impl::Custom(_) => self.custom_edit(Ed::Insert(ch.to_string())),
        }
    }

    fn custom_edit(&mut self, ed: Ed) {
        let Impl::Custom(d) = &mut self.backend else { return };
        let max = (d.lines.len() as f32 * LINE_H - 850.0).max(0.0);
        if let Ed::Wheel(dy) = ed {
            self.offset = (self.offset + dy).clamp(0.0, max);
            return;
        }
        ed.apply(d);
        let y = d.cursor.line as f32 * LINE_H;
        if y < self.offset {
            self.offset = y;
        } else if y + LINE_H > self.offset + 850.0 {
            self.offset = y + LINE_H - 850.0;
        }
    }
}

pub fn run(args: Args) -> iced::Result {
    let a = args.clone();
    iced::application(move || App::new(a.clone()), App::update, App::view)
        .title("spike-iced")
        .subscription(App::subscription)
        .theme(|_: &App| Theme::Dark)
        .default_font(crate::SANS)
        .window_size(Size::new(1600.0, 900.0))
        .centered()
        .run()
}

pub fn recorder(args: &Args) -> Recorder {
    let name = format!("{:?}", args.scenario).to_lowercase();
    Recorder::new("iced", &name)
}
