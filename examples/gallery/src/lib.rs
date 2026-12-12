//! Every widget of the toolkit in one window, a tab per family, all of them live: what a person looks at to see the
//! toolkit, and what the tests sweep in every built-in theme.

mod cli;
mod dock_page;
mod grid_page;
mod shapes;
mod states;
mod zoom_board;

pub use cli::{USAGE, run, still};
use dock_page::{first_dock, menus};
pub use grid_page::{GridInput, GridState};
use zelazo_app::{App, Element, Space, Task, ViewCx, WindowSpec};
use zelazo_ir::tokens::{color, motion};
use zelazo_ir::{Align, Dimension, Effects, FlexDirection, LayoutStyle, Size, WindowId};
pub use zelazo_shell::cli::CliError;
use zelazo_theme::Color;
use zelazo_widgets::{
    Bar, ColorInput, ColorPickerState, Date, DateInput, DatePickerState, DockInput, DockState, DropdownInput,
    DropdownState, ElementExt, MenuBarInput, MenuBarState, Series, Snack, SnackEnd, SnackbarInput, Snackbars,
    SpinBoxState, SpinInput, Split, TableColumn, TableInput, TableState, TreeInput, TreeRow, TreeState, ZoomInput,
    ZoomState, bar_chart, button, card, checkbox, color_picker, column, date_picker, dropdown, flatten_tree,
    line_chart, link, muted, pager, progress_bar, radio_group, row, slider, snackbar, spin_box, split_view, switch,
    table, tabs, text_input, tree_view, with_tooltip,
};

/// How many copies the spin box of the Controls page allows.
pub const COPIES: std::ops::RangeInclusive<i64> = 1..=99;

pub const PAGES: [&str; 11] = [
    "Controls", "Pickers", "Data", "Chart", "Layout", "Dock", "Shapes", "States", "More", "Disabled", "Grid",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Page(usize),
    Pressed,
    ResetPresses,
    Check(bool),
    Toggle(bool),
    Speed(usize),
    Copies(SpinInput),
    Name(String),
    Volume(f64),
    Date(DateInput),
    Color(ColorInput),
    Table(TableInput),
    Tree(TreeInput),
    Split(f32),
    Fruit(DropdownInput),
    Dock(DockInput),
    Menu(MenuBarInput),
    Snack(SnackbarInput),
    Zoom(ZoomInput),
    Grid(GridInput),
    /// A control of the States page was used: that page only shows.
    Shown,
}

pub struct Folder {
    pub id: String,
    pub children: Vec<Self>,
}

pub struct Gallery {
    pub page: usize,
    pub presses: u32,
    pub checked: bool,
    pub on: bool,
    pub speed: usize,
    pub copies: SpinBoxState,
    pub name: String,
    pub volume: f64,
    pub date: DatePickerState,
    pub color: ColorPickerState,
    pub table: TableState,
    pub folders: Vec<Folder>,
    pub tree: TreeState,
    pub tree_rows: Vec<TreeRow>,
    pub split: f32,
    pub fruit: DropdownState,
    pub dock: DockState,
    pub menu: MenuBarState,
    pub snacks: Snackbars,
    pub zoom: ZoomState,
    pub grid: GridState,
    /// The count a reset took away, back on the snack's Undo.
    pub reset_from: u32,
}

fn folders() -> Vec<Folder> {
    ["src", "tests", "docs"]
        .into_iter()
        .map(|top| Folder {
            id: top.to_owned(),
            children: (1..=4)
                .map(|i| Folder {
                    id: format!("{top}/part {i}"),
                    children: Vec::new(),
                })
                .collect(),
        })
        .collect()
}

impl Gallery {
    pub fn new(today: Date) -> Self {
        let mut gallery = Self {
            page: 0,
            presses: 0,
            checked: true,
            on: false,
            speed: 1,
            copies: SpinBoxState::new(1),
            name: String::new(),
            volume: 40.0,
            date: DatePickerState::new(today),
            color: ColorPickerState::new(Color::rgb(0, 229, 255)),
            table: TableState::new(vec![
                TableColumn::new("planet", "Planet", 120.0),
                TableColumn::new("moons", "Moons", 80.0),
                TableColumn::new("day", "Day (h)", 90.0),
            ]),
            folders: folders(),
            tree: TreeState::default(),
            tree_rows: Vec::new(),
            split: 260.0,
            fruit: DropdownState {
                open: false,
                selected: Some(0),
                ..DropdownState::default()
            },
            dock: first_dock(),
            menu: MenuBarState::default(),
            snacks: Snackbars::new("snacks"),
            zoom: ZoomState::default(),
            grid: GridState::default(),
            reset_from: 0,
        };
        gallery.tree.expanded.insert("src".to_owned());
        gallery.flatten();
        gallery
    }

    fn flatten(&mut self) {
        self.tree_rows = flatten_tree(
            &self.folders,
            |folder| &folder.children,
            |folder| folder.id.clone(),
            |folder| folder.id.rsplit('/').next().unwrap_or_default().to_owned(),
            &self.tree.expanded,
        );
    }

    fn controls(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        vec![
            row(
                cx,
                "buttons",
                Space::Sm,
                [
                    with_tooltip(
                        cx,
                        "primary",
                        button(cx, "primary", "Primary").on_press(Msg::Pressed),
                        "Counts the presses",
                    ),
                    button(cx, "secondary", "Secondary")
                        .kind(zelazo_widgets::ButtonKind::Secondary)
                        .on_press(Msg::Pressed),
                    muted("presses", format!("pressed {} times", self.presses)),
                    link("reset", "reset", Msg::ResetPresses),
                ],
            ),
            dropdown(
                cx,
                "fruit",
                "Fruit",
                &["Apple", "Pear", "Plum", "Cherry"].map(String::from),
                self.fruit,
                200.0,
                Msg::Fruit,
            ),
            checkbox(cx, "check", "A checkbox", self.checked).on_toggle(Msg::Check),
            switch(cx, "toggle", "A switch", self.on).on_toggle(Msg::Toggle),
            // Opacity with a motion: the switch fades the note in and out instead of flipping it.
            muted("fading", "The switch fades this note in and out").style(zelazo_ir::Style {
                foreground: Some(color::ON_SURFACE_MUTED.into()),
                effects: Effects {
                    opacity: Some(if self.on { 100 } else { 30 }),
                    motion: Some(motion::QUICK.into()),
                    ..Effects::default()
                }
                .into(),
                ..zelazo_ir::Style::default()
            }),
            radio_group(cx, "speed", "Speed", ["Slow", "Normal", "Fast"], Some(self.speed))
                .horizontal()
                .on_select(Msg::Speed),
            row(
                cx,
                "copies-row",
                Space::Sm,
                [
                    muted("copies-label", "Copies"),
                    spin_box(cx, "copies", "Copies", &self.copies, COPIES).build(Msg::Copies),
                ],
            ),
            text_input(cx, "name", "Name", self.name.clone())
                .placeholder("type here")
                .build()
                .on_input(Msg::Name),
            row(
                cx,
                "volume-row",
                Space::Sm,
                [
                    slider("volume", "Volume", self.volume, 0.0..=100.0)
                        .width(240.0)
                        .on_change(Msg::Volume),
                    muted("volume-value", format!("{:.0}", self.volume)),
                ],
            ),
            progress_bar("progress", "Volume", (self.volume / 100.0) as f32),
        ]
    }

    fn pickers(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        vec![
            row(
                cx,
                "pickers",
                Space::Lg,
                [
                    date_picker(cx, "date", "Date", self.date.shown)
                        .selected(self.date.selected)
                        .build(Msg::Date),
                    color_picker(cx, "color", "Color", &self.color, Msg::Color),
                ],
            )
            .layout(LayoutStyle {
                gap: cx.space(Space::Lg),
                align_items: Align::Start,
                ..LayoutStyle::default()
            }),
        ]
    }

    fn data(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        const PLANETS: [(&str, u32, f32); 8] = [
            ("Mercury", 0, 4222.6),
            ("Venus", 0, 2802.0),
            ("Earth", 1, 24.0),
            ("Mars", 2, 24.7),
            ("Jupiter", 95, 9.9),
            ("Saturn", 146, 10.7),
            ("Uranus", 28, 17.2),
            ("Neptune", 16, 16.1),
        ];
        let planets = table(cx, "planets", "Planets", &self.table.columns, PLANETS.len(), 260.0)
            .selected(self.table.selected)
            .sorted(self.table.sort)
            .build(
                |row, column| {
                    let (name, moons, day) = PLANETS.get(row).copied().unwrap_or(("", 0, 0.0));
                    match column {
                        0 => name.to_owned(),
                        1 => moons.to_string(),
                        _ => format!("{day:.1}"),
                    }
                },
                Msg::Table,
            );
        let tree = tree_view(cx, "folders", "Folders", &self.tree_rows, 260.0)
            .selected(self.tree.selected_row(&self.tree_rows))
            .build(Msg::Tree);
        vec![
            Element::container("data")
                .layout(LayoutStyle {
                    gap: cx.space(Space::Md),
                    ..LayoutStyle::default()
                })
                .child(Element::container("folders-box").layout(fixed(220.0)).child(tree))
                .child(Element::container("planets-box").layout(fixed(320.0)).child(planets)),
        ]
    }

    fn chart(cx: &ViewCx) -> Vec<Element<Msg>> {
        let wave = |phase: f64| {
            (0..=60)
                .map(|i| (f64::from(i), 50.0 + 40.0 * (f64::from(i) / 8.0 + phase).sin()))
                .collect()
        };
        vec![
            line_chart(
                cx,
                "waves",
                "Waves",
                &[
                    Series::new("first", color::ACCENT, wave(0.0)).area(),
                    Series::new("second", color::WARNING, wave(2.0)),
                ],
                560.0,
                220.0,
            ),
            bar_chart(
                cx,
                "weekdays",
                "Weekdays",
                &[("Mon", 12.0), ("Tue", 30.0), ("Wed", 18.5), ("Thu", 7.0), ("Fri", 41.0)]
                    .map(|(day, value)| Bar::new(day, value)),
                color::SUCCESS,
                560.0,
                180.0,
            ),
        ]
    }

    fn layout_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let first = column_box("left", "Left pane");
        let second = column_box("right", "Right pane: drag the divider or use the arrow keys on it");
        let panes = column(
            cx,
            "panes",
            Space::Md,
            [
                Element::container("split-box")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(540.0),
                            height: Dimension::Px(220.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .child(
                        split_view("split", Split::Horizontal, self.split, first, second)
                            .limits(120.0, 420.0)
                            .on_resize(Msg::Split),
                    ),
                pager(cx, "screens", "Screens", 4, (540.0, 120.0)).build(|index| {
                    card(
                        cx,
                        &format!("screen-{index}"),
                        vec![muted(
                            &format!("screen-{index}-text"),
                            format!("Screen {} of 4: drag sideways", index + 1),
                        )],
                    )
                }),
            ],
        );
        vec![
            row(cx, "layouts", Space::Md, [panes, self.zoomed(cx)]).layout(LayoutStyle {
                gap: cx.space(Space::Md),
                align_items: Align::Start,
                ..LayoutStyle::default()
            }),
        ]
    }
}

fn fixed(width: f32) -> LayoutStyle {
    LayoutStyle {
        direction: FlexDirection::Column,
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Auto,
        },
        shrink: 0.0,
        ..LayoutStyle::default()
    }
}

fn column_box(key: &str, text: &str) -> Element<Msg> {
    Element::container(format!("{key}-pane"))
        .layout(LayoutStyle {
            padding: zelazo_ir::Edges::all(12.0),
            ..LayoutStyle::default()
        })
        .child(muted(&format!("{key}-text"), text))
}

impl App for Gallery {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Page(page) => self.page = page.min(PAGES.len() - 1),
            Msg::Pressed => self.presses += 1,
            Msg::ResetPresses => {
                self.reset_from = std::mem::take(&mut self.presses);
                return self
                    .snacks
                    .show(Snack::new("Presses reset").action("Undo"))
                    .1
                    .map(Msg::Snack);
            }
            Msg::Snack(input) => {
                let (outcome, task) = self.snacks.apply(input);
                if outcome.is_some_and(|outcome| outcome.end == SnackEnd::Action) {
                    self.presses = self.reset_from;
                }
                return task.map(Msg::Snack);
            }
            Msg::Check(checked) => self.checked = checked,
            Msg::Toggle(on) => self.on = on,
            Msg::Speed(speed) => self.speed = speed,
            Msg::Copies(input) => drop(self.copies.apply(input, &COPIES, 1)),
            Msg::Name(name) => self.name = name,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Date(input) => drop(self.date.apply(input)),
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::Tree(input) => {
                self.tree.apply(input, &self.tree_rows);
                self.flatten();
            }
            Msg::Split(size) => self.split = size,
            Msg::Fruit(input) => drop(self.fruit.apply(input)),
            Msg::Dock(input) => self.dock.apply(input),
            Msg::Menu(input) => {
                if self.menu.apply(input, menus(true).len()) == Some((1, 0)) {
                    self.dock = first_dock();
                }
            }
            Msg::Zoom(input) => self.zoom.apply(input),
            Msg::Grid(input) => self.grid.apply(input),
            Msg::Shown => {}
        }
        Task::none()
    }

    fn windows(&self) -> Vec<WindowSpec> {
        self.dock.windows(dock_page::title, (420, 300))
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx) -> Element<Msg> {
        dock_page::window_view(&self.dock, id, cx)
    }

    fn window_closed(&self, id: WindowId) -> Option<Msg> {
        let panel = self.dock.floating_panel(id)?;
        Some(Msg::Dock(DockInput::Redock(panel.to_owned())))
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let content = match self.page {
            0 => self.controls(cx),
            1 => self.pickers(cx),
            2 => self.data(cx),
            3 => Self::chart(cx),
            4 => self.layout_page(cx),
            5 => self.dock_page(cx),
            6 => shapes::page(),
            7 => states::page(cx),
            8 => states::more(cx),
            10 => self.grid_page(cx),
            _ => states::disabled_pickers(cx),
        };
        let panel = column(cx, "page-content", Space::Md, content);
        Element::container("gallery")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: zelazo_ir::Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .with_children([
                tabs(cx, "pages", PAGES, self.page).on_select(panel, Msg::Page),
                muted(
                    "hint",
                    "Themes: --theme dark, light or neon, or set {\"theme\":{\"builtin\":\"neon\"}} over the protocol",
                ),
            ])
            .with_children(snackbar(cx, &self.snacks, Msg::Snack))
    }
}
