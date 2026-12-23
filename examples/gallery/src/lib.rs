//! Every widget of the toolkit in one window, a tab per family, all of them live: what a person looks at to see the
//! toolkit, and what the tests sweep in every built-in theme.

mod cli;
mod countries;
mod dock_page;
mod fit;
mod grid_page;
mod shapes;
mod states;
mod zoom_board;

pub use cli::{USAGE, run, still};
use dock_page::{first_dock, menus};
pub use grid_page::{GridInput, GridState};
use zelazo_app::{App, Element, Haptic, Space, Task, ViewCx, WindowSpec};
use zelazo_ir::{
    Align, Dimension, Effects, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size, WindowId,
    tokens::{color, motion},
};
pub use zelazo_shell::cli::CliError;
use zelazo_theme::{Builtin, Color, Theme};
use zelazo_widgets::{
    Bar, ColorInput, ColorPickerState, ComboInput, ComboOptions, ComboState, Date, DateInput, DatePickerState,
    DockInput, DockState, DropdownInput, DropdownState, ElementExt, MenuBarInput, MenuBarState, NumberInput,
    NumberSpec, NumberState, RangeInput, RangeState, Series, Snack, SnackEnd, SnackbarInput, Snackbars, Span,
    SpinBoxState, SpinInput, Split, TableColumn, TableInput, TableState, TimeInput, TimePickerState, TreeInput,
    TreeRow, TreeState, ZoomInput, ZoomState, bar_chart, button, card, checkbox, color_picker, column, combo_box,
    date_picker, drag_value, dropdown, flatten_tree, group_box, line_chart, link, muted, pager, progress_bar,
    radio_group, range_slider, rich_text, row, slider, snackbar, spin_box, spinner, split_view, switch, table, tabs,
    text_input, time_picker, tree_view, with_tooltip,
};

/// How many copies the spin box of the Controls page allows.
pub const COPIES: std::ops::RangeInclusive<i64> = 1..=99;

pub const PAGES: [&str; 11] = [
    "Controls", "Pickers", "Data", "Chart", "Layout", "Dock", "Shapes", "States", "More", "Disabled", "Grid",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Page(usize),
    Theme(Builtin),
    Pressed,
    ResetPresses,
    Check(bool),
    Toggle(bool),
    Speed(usize),
    Copies(SpinInput),
    Zoomed(NumberInput),
    Name(String),
    Volume(f64),
    Price(RangeInput),
    Date(DateInput),
    Time(TimeInput),
    Color(ColorInput),
    Table(TableInput),
    Tree(TreeInput),
    Split(f32),
    Fruit(DropdownInput),
    Country(ComboInput),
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
    pub zoomed: NumberState,
    zoomed_spec: NumberSpec,
    pub name: String,
    pub volume: f64,
    pub price: RangeState,
    pub date: DatePickerState,
    pub time: TimePickerState,
    pub color: ColorPickerState,
    pub table: TableState,
    pub folders: Vec<Folder>,
    pub tree: TreeState,
    pub tree_rows: Vec<TreeRow>,
    pub split: f32,
    pub fruit: DropdownState,
    pub country: ComboState,
    countries: ComboOptions,
    pub dock: DockState,
    pub menu: MenuBarState,
    pub snacks: Snackbars,
    pub zoom: ZoomState,
    pub grid: GridState,
    /// The count a reset took away, back on the snack's Undo.
    pub reset_from: u32,
}

/// The tree of the Data page: this many folders with this many files each, to try a large hierarchy.
const TOP_FOLDERS: usize = 500;
const FILES_PER_FOLDER: usize = 100;
/// The folder the Data page opens.
const OPEN_FOLDER: &str = "folder 0001";
/// Rows of the table of the Data page.
const TABLE_ROWS: usize = 100_000;

fn folders() -> Vec<Folder> {
    (1..=TOP_FOLDERS)
        .map(|top| {
            let id = format!("folder {top:04}");
            Folder {
                children: (1..=FILES_PER_FOLDER)
                    .map(|i| Folder {
                        id: format!("{id}/file {i:03}"),
                        children: Vec::new(),
                    })
                    .collect(),
                id,
            }
        })
        .collect()
}

/// A made-up planet for row `row`: the same numbers every time, spread so that columns look like data.
fn planet(row: usize, column: usize) -> String {
    match column {
        0 => format!("Planet {:06}", row + 1),
        1 => ((row * 7919) % 150).to_string(),
        _ => format!("{:.1}", 8.0 + ((row * 104_729) % 40_000) as f32 / 10.0),
    }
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
            zoomed: NumberState::new(1.25),
            zoomed_spec: NumberSpec::new(0.25..=8.0).step(0.05).suffix(" x"),
            name: String::new(),
            volume: 40.0,
            price: RangeState::new(20.0, 65.0),
            date: DatePickerState::new(today),
            time: TimePickerState::default(),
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
            country: ComboState::new("Poland"),
            countries: countries::countries(),
            dock: first_dock(),
            menu: MenuBarState::default(),
            snacks: Snackbars::new("snacks"),
            zoom: ZoomState::default(),
            grid: GridState::default(),
            reset_from: 0,
        };
        gallery.tree.expanded.insert(OPEN_FOLDER.to_owned());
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
            rich_text(
                cx,
                "rich",
                &[
                    Span::plain("One paragraph with "),
                    Span::strong("bold"),
                    Span::plain(", "),
                    Span::emphasis("italic"),
                    Span::plain(" and "),
                    Span::code("code"),
                    Span::plain(" words, and a "),
                    Span::link("link that wraps with the text", Msg::ResetPresses),
                    Span::plain(". It flows over lines as one text."),
                ],
            )
            .layout(LayoutStyle {
                direction: FlexDirection::Row,
                wrap: true,
                size: zelazo_ir::Size {
                    width: Dimension::Px(fit::width(cx, 360.0)),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            }),
            row(
                cx,
                "choices",
                Space::Sm,
                [
                    dropdown(
                        cx,
                        "fruit",
                        "Fruit",
                        &["Apple", "Pear", "Plum", "Cherry"].map(String::from),
                        self.fruit,
                        200.0,
                        Msg::Fruit,
                    ),
                    combo_box(cx, "country", "Country", &self.countries, &self.country)
                        .placeholder("a country")
                        .no_matches("No such country")
                        .build(Msg::Country),
                ],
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
                    muted("zoomed-label", "Zoom (drag or click)"),
                    drag_value(cx, "zoomed", "Zoom", &self.zoomed, &self.zoomed_spec).build(Msg::Zoomed),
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
                    range_slider(cx, "price", "Price", &self.price, 0.0..=100.0)
                        .thumb_names("Price from", "Price to")
                        .ticks(10.0)
                        .build(Msg::Price),
                    muted("price-value", format!("{:.0} - {:.0}", self.price.low, self.price.high)),
                ],
            ),
            progress_bar("progress", "Volume", (self.volume / 100.0) as f32),
        ]
    }

    fn pickers(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        vec![
            group_box(
                cx,
                "busy",
                "Working",
                [row(
                    cx,
                    "busy-row",
                    Space::Md,
                    [
                        spinner("spinner", "Loading", 24.0),
                        muted("busy-note", "Something of unknown length"),
                    ],
                )],
            )
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: zelazo_ir::Size {
                    width: Dimension::Px(fit::width(cx, 360.0)),
                    height: Dimension::Auto,
                },
                padding: zelazo_ir::Edges::all(cx.space(Space::Md)),
                gap: cx.space(Space::Sm),
                ..LayoutStyle::default()
            }),
            row(
                cx,
                "pickers",
                Space::Lg,
                [
                    date_picker(cx, "date", "Date", self.date.shown)
                        .selected(self.date.selected)
                        .build(Msg::Date),
                    color_picker(cx, "color", "Color", &self.color, Msg::Color),
                    time_picker(cx, "time", "Time", self.time.time).build(Msg::Time),
                ],
            )
            .layout(LayoutStyle {
                gap: cx.space(Space::Lg),
                align_items: Align::Start,
                // The pickers go under each other where the window is too narrow for both.
                wrap: true,
                ..LayoutStyle::default()
            }),
        ]
    }

    /// A button for each built-in theme, the one in use pressed in: the look changes while the page stays.
    fn theme_bar(cx: &ViewCx) -> Element<Msg> {
        let buttons = Builtin::ALL.iter().map(|&theme| {
            let name = theme.as_str();
            let key = format!("theme-{name}");
            let label = name.replace('_', " ");
            let themed = button(cx, key, label);
            let themed = if cx.theme().name == name {
                themed
            } else {
                themed.secondary()
            };
            themed.on_press(Msg::Theme(theme))
        });
        row(cx, "themes", Space::Sm, buttons)
    }

    fn data(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let planets = table(cx, "planets", "Planets", &self.table.columns, TABLE_ROWS, 260.0)
            .selected(self.table.selected)
            .sorted(self.table.sort)
            .build(planet, Msg::Table);
        let tree = tree_view(cx, "folders", "Folders", &self.tree_rows, 260.0)
            .selected(self.tree.selected_row(&self.tree_rows))
            .build(Msg::Tree);
        vec![
            Element::container("data")
                .layout(LayoutStyle {
                    gap: cx.space(Space::Md),
                    wrap: true,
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
                fit::width(cx, 560.0),
                220.0,
            ),
            bar_chart(
                cx,
                "weekdays",
                "Weekdays",
                &[("Mon", 12.0), ("Tue", 30.0), ("Wed", 18.5), ("Thu", 7.0), ("Fri", 41.0)]
                    .map(|(day, value)| Bar::new(day, value)),
                color::SUCCESS,
                fit::width(cx, 560.0),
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
                            width: Dimension::Px(fit::width(cx, 540.0)),
                            height: Dimension::Px(220.0),
                        },
                        ..LayoutStyle::default()
                    })
                    .child(
                        split_view("split", Split::Horizontal, self.split, first, second)
                            .limits(120.0, (fit::width(cx, 540.0) - 120.0).max(120.0))
                            .on_resize(Msg::Split),
                    ),
                pager(cx, "screens", "Screens", 4, (fit::width(cx, 540.0), 120.0)).build(|index| {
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
        // Side by side only where both fit: the split and the zoom board are about 800 units wide together.
        let stacked = fit::width(cx, SIDE_BY_SIDE) < SIDE_BY_SIDE;
        let direction = if stacked {
            FlexDirection::Column
        } else {
            FlexDirection::Row
        };
        vec![
            if stacked {
                column(cx, "layouts", Space::Md, [panes, self.zoomed(cx)])
            } else {
                row(cx, "layouts", Space::Md, [panes, self.zoomed(cx)])
            }
            .layout(LayoutStyle {
                direction,
                gap: cx.space(Space::Md),
                align_items: Align::Start,
                ..LayoutStyle::default()
            }),
        ]
    }
}

const SIDE_BY_SIDE: f32 = 800.0;

/// A page of fixed-size boards: on a screen narrower than they are, a drag moves them sideways instead of cutting them
/// off.
fn sideways(cx: &ViewCx, page: Vec<Element<Msg>>) -> Vec<Element<Msg>> {
    vec![
        Element::container("sideways")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                overflow_x: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .drag_scrolls(None)
            .with_children(page),
    ]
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
            Msg::Theme(theme) => return Task::set_theme(Theme::builtin(theme)),
            Msg::Pressed => {
                self.presses += 1;
                return Task::haptic(Haptic::Tick);
            }
            Msg::ResetPresses => {
                self.reset_from = std::mem::take(&mut self.presses);
                let shown = self
                    .snacks
                    .show(Snack::new("Presses reset").action("Undo"))
                    .1
                    .map(Msg::Snack);
                return Task::batch([Task::haptic(Haptic::Buzz), shown]);
            }
            Msg::Snack(input) => {
                let (outcome, task) = self.snacks.apply(input);
                if outcome.is_some_and(|outcome| outcome.end == SnackEnd::Action) {
                    self.presses = self.reset_from;
                }
                return task.map(Msg::Snack);
            }
            Msg::Check(checked) => {
                self.checked = checked;
                return Task::haptic(Haptic::Tick);
            }
            Msg::Toggle(on) => {
                self.on = on;
                return Task::haptic(Haptic::Tick);
            }
            Msg::Speed(speed) => {
                self.speed = speed;
                return Task::haptic(Haptic::Tick);
            }
            Msg::Copies(input) => drop(self.copies.apply(input, &COPIES, 1)),
            Msg::Zoomed(input) => drop(self.zoomed.apply(input, &self.zoomed_spec)),
            Msg::Name(name) => self.name = name,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Price(input) => drop(self.price.apply(input)),
            Msg::Date(input) => drop(self.date.apply(input)),
            Msg::Time(input) => self.time.apply(input),
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::Tree(input) => {
                self.tree.apply(input, &self.tree_rows);
                self.flatten();
            }
            Msg::Split(size) => self.split = size,
            Msg::Fruit(input) => drop(self.fruit.apply(input)),
            Msg::Country(input) => drop(self.country.apply(input, &self.countries)),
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
            6 => sideways(cx, shapes::page()),
            7 => sideways(cx, states::page(cx)),
            8 => sideways(cx, states::more(cx)),
            10 => self.grid_page(cx),
            _ => states::disabled_pickers(cx),
        };
        let panel = column(cx, "page-content", Space::Md, content);
        Element::container("gallery")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                padding: padded_by_system(
                    zelazo_ir::Edges::symmetric(cx.space(Space::Sm), cx.space(Space::Lg)),
                    cx,
                ),
                ..LayoutStyle::default()
            })
            .child(
                Element::container("gallery-scroll")
                    .layout(LayoutStyle {
                        direction: FlexDirection::Column,
                        gap: cx.space(Space::Md),
                        grow: 1.0,
                        min_size: Size {
                            width: Dimension::Auto,
                            height: Dimension::Px(0.0),
                        },
                        overflow_y: Overflow::ScrollHidden,
                        ..LayoutStyle::default()
                    })
                    .drag_scrolls(None)
                    .reveals_focus(RevealFocus::Nearest)
                    .with_children([
                        tabs(cx, "pages", PAGES, self.page).on_select(panel, Msg::Page),
                        Self::theme_bar(cx),
                    ]),
            )
            .with_children(snackbar(cx, &self.snacks, Msg::Snack))
    }
}

/// `padding` and, on top of it, what the system covers at the edges of the window (Android's bars).
fn padded_by_system(padding: zelazo_ir::Edges<f32>, cx: &ViewCx) -> zelazo_ir::Edges<f32> {
    let covered = cx.safe_area();
    zelazo_ir::Edges {
        top: padding.top + covered.top,
        right: padding.right + covered.right,
        bottom: padding.bottom + covered.bottom,
        left: padding.left + covered.left,
    }
}
