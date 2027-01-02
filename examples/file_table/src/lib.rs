//! Every file under a directory in one table: the scan runs as a background task, the table builds only the rows on
//! screen, so a tree of a million files sorts and scrolls like a short one.

mod cli;
pub mod folders;
pub mod scan;

use std::{fmt::Write as _, path::PathBuf, sync::Arc};

pub use cli::{USAGE, loaded, run};
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size};
pub use zelazo_shell::cli::CliError;
use zelazo_widgets::{
    SortOrder, TableColumn, TableInput, TableOutcome, TableState, TreeInput, TreeOutcome, TreeRow, TreeState, button,
    heading, muted, row, table, tree_view,
};

use crate::{
    folders::{ALL, Folder, contains, folder_rows, folders},
    scan::{Listing, human_size, scan, utc_time},
};

pub const TABLE_KEY: &str = "files";
pub const TREE_KEY: &str = "folders";
const TREE_WIDTH: f32 = 240.0;
pub const TABLE_HEIGHT: f32 = 400.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Table(TableInput),
    Folder(TreeInput),
    Rescan,
    Scanned(Arc<Listing>),
}

/// Where the listing comes from: a directory on disk, or made-up files for tests and pictures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Directory(PathBuf),
    Synthetic(usize),
}

pub struct FileTable {
    pub source: Source,
    pub listing: Arc<Listing>,
    pub table: TableState,
    pub top: Folder,
    pub tree: TreeState,
    pub tree_rows: Vec<TreeRow>,
    /// Row `i` of the table shows entry `order[i]`: the files of the selected folder, sorted.
    pub order: Vec<usize>,
    /// Where each entry falls among all by path, and by type then path once sorted by type: sorting compares no
    /// strings.
    ranks: Ranks,
    /// Bytes of the whole listing, summed once per scan: the status line is built in every scrolled frame.
    total_size: u64,
    pub scanning: bool,
    pub opened: Option<String>,
}

impl FileTable {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            listing: Arc::default(),
            table: TableState::new(vec![
                TableColumn::new("name", "Name", 360.0).grows(1.0),
                TableColumn::new("size", "Size", 100.0),
                TableColumn::new("kind", "Type", 70.0),
                TableColumn::new("modified", "Modified (UTC)", 150.0),
            ]),
            top: Folder::default(),
            tree: TreeState {
                expanded: [ALL.to_owned()].into(),
                selected: Some(ALL.to_owned()),
                ..TreeState::default()
            },
            tree_rows: Vec::new(),
            order: Vec::new(),
            ranks: Ranks::default(),
            total_size: 0,
            scanning: false,
            opened: None,
        }
    }

    /// The listing the source gives, read on a background thread; a newer scan takes the place of one still running.
    pub fn scan_task(&self) -> Task<Msg> {
        let source = self.source.clone();
        Task::run(move || {
            Msg::Scanned(Arc::new(match source {
                Source::Directory(path) => scan(&path),
                Source::Synthetic(count) => scan::synthetic(count),
            }))
        })
        .named("scan")
    }

    fn go_to_path(&mut self, letter: char, at_ms: u64) {
        let (entries, order) = (&self.listing.entries, &self.order);
        self.table.go_to_name(letter, at_ms, order.len(), |row| {
            let entry = order.get(row).and_then(|&at| entries.get(at));
            entry.map_or("", |entry| entry.path.as_str())
        });
    }

    fn entry(&self, row: usize) -> Option<&scan::Entry> {
        self.order.get(row).and_then(|&index| self.listing.entries.get(index))
    }

    /// The files of the selected folder, in the current sort.
    fn refilter(&mut self) {
        let folder = self.tree.selected.clone().unwrap_or_default();
        let entries = &self.listing.entries;
        self.order = (0..entries.len())
            .filter(|&index| entries.get(index).is_some_and(|entry| contains(&folder, &entry.path)))
            .collect();
        self.table.deselect();
        let (column, order) = self.table.sort.unwrap_or((0, SortOrder::Ascending));
        self.sort(column, order);
    }

    fn sort(&mut self, column: usize, order: SortOrder) {
        let before = self.order.clone();
        let entries = &self.listing.entries;
        if column == 2 && self.ranks.by_kind.is_empty() {
            self.ranks.by_kind = ranks(entries.iter().map(|entry| (entry.kind.as_str(), entry.path.as_str())));
        }
        let ranks = &self.ranks;
        let key = |&index: &usize| -> (u64, usize) {
            let by_path = ranks.by_path.get(index).copied().unwrap_or(index);
            match (column, entries.get(index)) {
                (1, Some(entry)) => (entry.size, by_path),
                (2, _) => (0, ranks.by_kind.get(index).copied().unwrap_or(index)),
                (3, Some(entry)) => (entry.modified, by_path),
                _ => (0, by_path),
            }
        };
        self.order.sort_by_cached_key(key);
        if order == SortOrder::Descending {
            self.order.reverse();
        }
        let mut place = vec![0; entries.len()];
        for (row, &entry) in self.order.iter().enumerate() {
            if let Some(slot) = place.get_mut(entry) {
                *slot = row;
            }
        }
        // The selection stays on the same files, wherever the sort put them.
        self.table.rows_moved(|row| place.get(*before.get(row)?).copied());
    }

    pub fn status(&self) -> String {
        if self.scanning {
            return format!("Scanning {}...", self.describe_source());
        }
        let mut status = format!(
            "{} files, {} in {}",
            self.listing.entries.len(),
            human_size(self.total_size),
            self.describe_source()
        );
        if self.listing.unreadable > 0 {
            let _ = write!(status, ", {} unreadable", self.listing.unreadable);
        }
        if self.listing.truncated {
            status.push_str(", cut at the limit");
        }
        let chosen = self.table.chosen.len();
        if chosen > 1 {
            let _ = write!(status, ", {chosen} selected");
        }
        if let Some(opened) = &self.opened {
            let _ = write!(status, " | opened {opened}");
        }
        status
    }

    fn describe_source(&self) -> String {
        match &self.source {
            Source::Directory(path) => path.display().to_string(),
            Source::Synthetic(count) => format!("{count} made-up files"),
        }
    }
}

#[derive(Default)]
struct Ranks {
    by_path: Vec<usize>,
    by_kind: Vec<usize>,
}

impl Ranks {
    fn of(entries: &[scan::Entry]) -> Self {
        Self {
            by_path: ranks(entries.iter().map(|entry| ("", entry.path.as_str()))),
            by_kind: Vec::new(),
        }
    }
}

/// The place of every key in the sorted keys, by the key's index.
fn ranks<'a>(keys: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<usize> {
    let mut sorted: Vec<((&str, &str), usize)> = keys.zip(0..).collect();
    sorted.sort_unstable();
    let mut rank = vec![0; sorted.len()];
    for (position, (_, index)) in sorted.into_iter().enumerate() {
        if let Some(slot) = rank.get_mut(index) {
            *slot = position;
        }
    }
    rank
}

impl App for FileTable {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Rescan => {
                self.scanning = true;
                return self.scan_task();
            }
            Msg::Scanned(listing) => {
                self.scanning = false;
                self.top = folders(&listing, &self.describe_source());
                self.ranks = Ranks::of(&listing.entries);
                self.total_size = listing.entries.iter().map(|entry| entry.size).sum();
                self.listing = listing;
                self.tree_rows = folder_rows(&self.top, &self.tree.expanded);
                if self.tree.selected_row(&self.tree_rows).is_none() {
                    self.tree.selected = Some(ALL.to_owned());
                }
                self.refilter();
            }
            Msg::Folder(input) => {
                let before = self.tree.selected.clone();
                if let TreeOutcome::Activated(_) = self.tree.apply(input, &self.tree_rows) {
                    // Opening a folder by Enter or a double click also shows what is inside it.
                    if let Some(row) = self.tree.selected_row(&self.tree_rows)
                        && self
                            .tree_rows
                            .get(row)
                            .is_some_and(|row| row.has_children && !row.expanded)
                    {
                        self.tree.apply(TreeInput::Toggle(row), &self.tree_rows);
                    }
                }
                self.tree_rows = folder_rows(&self.top, &self.tree.expanded);
                if self.tree.selected != before {
                    self.refilter();
                }
            }
            Msg::Table(input) => match self.table.apply(input) {
                TableOutcome::Sorted { column, order } => self.sort(column, order),
                TableOutcome::Activated(row) => self.opened = self.entry(row).map(|entry| entry.path.clone()),
                TableOutcome::Typed { letter, at_ms } => self.go_to_path(letter, at_ms),
                _ => {}
            },
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let toolbar = row(
            cx,
            "toolbar",
            Space::Sm,
            [button(cx, "rescan", "Scan again").on_press(Msg::Rescan)],
        );
        let files = table(
            cx,
            TABLE_KEY,
            "Files",
            &self.table.columns,
            self.order.len(),
            TABLE_HEIGHT,
        )
        .selects_many(&self.table.chosen)
        .rubber_band(self.table.band())
        .sorted(self.table.sort)
        .reveal_selected(self.table.reveal)
        .hears_letters(true)
        .build(
            |row, column| {
                let Some(entry) = self.entry(row) else {
                    return String::new();
                };
                match column {
                    0 => entry.path.clone(),
                    1 => human_size(entry.size),
                    2 => entry.kind.clone(),
                    _ => utc_time(entry.modified),
                }
            },
            Msg::Table,
        );
        let folders = tree_view(cx, TREE_KEY, "Folders", &self.tree_rows)
            .height(TABLE_HEIGHT)
            .selected(self.tree.selected_row(&self.tree_rows))
            .reveal_selected(self.tree.reveal)
            .sticky_parents(true)
            .keep_rows_in_view()
            .build(Msg::Folder);
        let panes = Element::container("panes")
            .layout(LayoutStyle {
                gap: cx.space(Space::Md),
                ..LayoutStyle::default()
            })
            .child(
                Element::container("folders-pane")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(TREE_WIDTH),
                            height: Dimension::Auto,
                        },
                        shrink: 0.0,
                        ..LayoutStyle::default()
                    })
                    .child(folders),
            )
            .child(
                Element::container("files-pane")
                    .layout(LayoutStyle {
                        grow: 1.0,
                        basis: Dimension::Px(0.0),
                        min_size: Size {
                            width: Dimension::Px(0.0),
                            height: Dimension::Auto,
                        },
                        ..LayoutStyle::default()
                    })
                    .child(files),
            );
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: Edges::all(cx.space(Space::Lg)),
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .reveals_focus(RevealFocus::Nearest)
            .with_children([
                heading("title", "Files"),
                toolbar,
                panes,
                muted("status", self.status()),
            ])
    }
}
