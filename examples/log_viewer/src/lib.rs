//! A live log: lines arrive from a background task every tick, the list builds only the lines on screen, a filter
//! and level switches narrow it, and the view follows the end until the user scrolls away from it. A second window counts the
//! lines of each level as they come.

mod cli;
pub mod feed;

use std::{fmt::Write as _, time::Duration};

pub use cli::{USAGE, run, still};
use zelazo_app::{App, Element, Space, Task, ViewCx, WindowSpec};
use zelazo_ir::{
    Edges, FlexDirection, LayoutStyle, Style, TextOverflow, Token, WindowId,
    tokens::{color, typography},
};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{
    ElementExt, button, checkbox, column, heading, input_group, muted, row_wrap, text_input, virtual_list,
};

use crate::feed::{Feed, Level, Line};

pub const LIST_KEY: &str = "log";
pub const ROW_HEIGHT: f32 = 20.0;
/// The oldest lines go beyond this, so a log that runs for days cannot eat the memory.
pub const MAX_LINES: usize = 2_000_000;
/// The pause after the last keystroke before the filter runs over the lines: typing a word filters once, not per
/// letter.
pub const FILTER_DELAY: Duration = Duration::from_millis(150);
/// The window that counts the lines of each level.
pub const COUNTS: WindowId = WindowId(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// What the filter field holds now; the lines follow `FILTER_DELAY` after the last keystroke.
    Filter(String),
    /// The filter text a keystroke set, once its delay passed; stale when another keystroke came since.
    ApplyFilter(String),
    ShowLevel(Level, bool),
    /// Back to the newest line.
    Follow,
    /// What a tick read, and the feed to read from next.
    Arrived(Vec<Line>, Feed),
    ShowCounts(bool),
}

pub struct LogViewer {
    pub lines: Vec<Line>,
    /// Indexes into `lines` of what the filter and the level switches let through, in order.
    pub shown: Vec<usize>,
    /// What the filter field shows; `filter` is what the shown lines are filtered by.
    pub typed: String,
    pub filter: String,
    pub levels: [bool; 4],
    /// How many times the user asked for the newest line.
    pub follow: u64,
    /// The feed to read next; `None` when nothing is live (pictures, tests).
    pub feed: Option<Feed>,
    pub tick: Duration,
    /// Lines dropped from the start to stay under [`MAX_LINES`].
    pub dropped: u64,
    pub counts_open: bool,
}

impl LogViewer {
    pub fn new(feed: Option<Feed>) -> Self {
        Self {
            lines: Vec::new(),
            shown: Vec::new(),
            typed: String::new(),
            filter: String::new(),
            levels: [true; 4],
            follow: 0,
            feed,
            tick: feed::TICK,
            dropped: 0,
            counts_open: false,
        }
    }

    fn passes(&self, line: &Line) -> bool {
        self.levels.get(line.level as usize).copied().unwrap_or(true)
            && (self.filter.is_empty() || line.text.contains(&self.filter))
    }

    fn refilter(&mut self) {
        self.shown = (0..self.lines.len())
            .filter(|&index| self.lines.get(index).is_some_and(|line| self.passes(line)))
            .collect();
    }

    /// Appends lines and lets the filter see only the new ones, so a tick costs its own lines, not the whole log.
    pub fn append(&mut self, lines: Vec<Line>) {
        let start = self.lines.len();
        self.lines.extend(lines);
        let added: Vec<usize> = (start..self.lines.len())
            .filter(|&index| self.lines.get(index).is_some_and(|line| self.passes(line)))
            .collect();
        self.shown.extend(added);
        if self.lines.len() > MAX_LINES {
            let excess = self.lines.len() - MAX_LINES / 2;
            self.lines.drain(..excess);
            self.dropped += excess as u64;
            self.refilter();
        }
    }

    /// The task that reads the feed after one tick.
    pub fn next_tick(&self) -> Task<Msg> {
        let (Some(feed), tick) = (self.feed.clone(), self.tick) else {
            return Task::none();
        };
        Task::run(move || {
            std::thread::sleep(tick);
            let (lines, feed) = feed.read();
            Msg::Arrived(lines, feed)
        })
    }

    pub fn status(&self) -> String {
        let mut status = format!("{} of {} lines", self.shown.len(), self.lines.len());
        if self.dropped > 0 {
            let _ = write!(status, ", {} oldest dropped", self.dropped);
        }
        status
    }
}

fn level_color(level: Level) -> Option<Token> {
    match level {
        Level::Error => Some(Token::new(color::DANGER)),
        Level::Warn => Some(Token::new(color::WARNING)),
        Level::Debug => Some(Token::new(color::ON_SURFACE_MUTED)),
        Level::Info => None,
    }
}

impl App for LogViewer {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Filter(text) => {
                self.typed.clone_from(&text);
                return Task::after(FILTER_DELAY, Msg::ApplyFilter(text));
            }
            Msg::ApplyFilter(text) if text == self.typed => {
                self.filter = text;
                self.refilter();
            }
            Msg::ApplyFilter(_) => {}
            Msg::ShowLevel(level, shown) => {
                if let Some(slot) = self.levels.get_mut(level as usize) {
                    *slot = shown;
                }
                self.refilter();
            }
            Msg::Follow => self.follow += 1,
            Msg::ShowCounts(open) => self.counts_open = open,
            Msg::Arrived(lines, feed) => {
                self.append(lines);
                self.feed = Some(feed);
                return self.next_tick();
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let filter = text_input(cx, "filter", "Filter", self.typed.clone())
            .placeholder("text to look for")
            .build()
            .on_input(Msg::Filter)
            .focused_by_typing();
        let filter = input_group(cx, filter)
            .clear_button("Clear the filter", Msg::Filter(String::new()))
            .build();
        let mut controls = vec![filter];
        for level in Level::ALL {
            let key = format!("level-{}", level.name().to_lowercase());
            let shown = self.levels.get(level as usize).copied().unwrap_or(true);
            controls.push(checkbox(cx, &key, level.name(), shown).on_toggle(move |on| Msg::ShowLevel(level, on)));
        }
        controls.push(button(cx, "follow", "To the newest").on_press(Msg::Follow));
        controls.push(button(cx, "counts", "Counts").on_press(Msg::ShowCounts(true)));
        let mut status = self.status();
        if cx.keep_at_end_on_request(LIST_KEY, self.follow) {
            status.push_str(", following the end");
        }
        let list =
            virtual_list(cx, LIST_KEY, "Log", self.shown.len(), cx.line_box(ROW_HEIGHT)).keep_at_end(self.follow);
        let log = list.build(|row| {
            let line = self.shown.get(row).and_then(|&index| self.lines.get(index));
            let (text, level) = line.map_or((String::new(), Level::Info), |line| (line.text.clone(), line.level));
            Element::text(format!("line-{row}"), text)
                .layout(LayoutStyle {
                    padding: Edges::symmetric(0.0, cx.space(Space::Sm)),
                    ..LayoutStyle::default()
                })
                .style(
                    Style {
                        typography: Some(Token::new(typography::MONO)),
                        foreground: level_color(level),
                        ..Style::default()
                    }
                    .text_overflow(TextOverflow::Ellipsis),
                )
        });
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .with_children([
                heading("title", "Log"),
                row_wrap(cx, "controls", Space::Md, controls),
                log,
                muted("status", status),
            ])
    }

    fn windows(&self) -> Vec<WindowSpec> {
        if self.counts_open {
            vec![WindowSpec::new(COUNTS, "zelazo log counts", 260, 220)]
        } else {
            Vec::new()
        }
    }

    fn window_view(&self, _: WindowId, cx: &ViewCx) -> Element<Msg> {
        let mut counts = [0usize; 4];
        for line in &self.lines {
            if let Some(count) = counts.get_mut(line.level as usize) {
                *count += 1;
            }
        }
        let mut children: Vec<Element<Msg>> = Level::ALL
            .iter()
            .map(|&level| {
                let count = counts.get(level as usize).copied().unwrap_or(0);
                Element::text(
                    format!("count-{}", level.name().to_lowercase()),
                    format!("{}: {count}", level.name()),
                )
                .style(
                    Style {
                        foreground: level_color(level),
                        ..Style::default()
                    }
                    .text_overflow(TextOverflow::Ellipsis),
                )
            })
            .collect();
        children.push(button(cx, "close-counts", "Close").on_press(Msg::ShowCounts(false)));
        Element::container("counts-page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                padding: Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .child(column(cx, "counts", Space::Sm, children))
    }

    fn window_closed(&self, _: WindowId) -> Option<Msg> {
        Some(Msg::ShowCounts(false))
    }
}
