//! Every widget of the toolkit in one window, a tab per family, all of them live: what a person looks at to see the
//! toolkit, and what the tests sweep in every built-in theme.

mod baskets;
mod cli;
mod contacts;
mod controls_page;
mod countries;
mod data_page;
mod dock_page;
mod feed;
mod fit;
mod grid_page;
mod layout_page;
mod marks_page;
mod palette;
mod playlist;
mod queue;
mod shapes;
mod states;
mod zoom_board;

pub use baskets::{BasketMsg, Baskets};
pub use cli::{USAGE, run, still};
pub use contacts::Contacts;
pub use data_page::Folder;
use data_page::OPEN_FOLDER;
use dock_page::{first_dock, menus, pick_view};
pub use feed::{Feed, FeedMsg};
pub use grid_page::{GridInput, GridState};
pub use marks_page::{MarkMsg, Marks};
pub use playlist::{Playlist, PlaylistMsg};
pub use queue::{Queue, QueueMsg};
use zelazo_app::{App, Element, Haptic, Space, Task, ViewCx, WindowSpec};
use zelazo_ir::{Align, Dimension, FlexDirection, LayoutStyle, Overflow, RevealFocus, Size, WindowId, tokens::color};
pub use zelazo_shell::cli::CliError;
use zelazo_theme::{Builtin, Color, Theme};
use zelazo_widgets::{
    Bar, ColorButtonInput, ColorButtonState, ColorInput, ColorPickerState, ComboInput, ComboOptions, ComboState, Date,
    DateInput, DatePickerState, DockInput, DockState, DropdownInput, DropdownState, MenuBarInput, MenuBarState,
    NumberInput, NumberSpec, NumberState, OptionSections, PaletteInput, PaletteState, RangeInput, RangeState, Series,
    Slice, Snack, SnackEnd, SnackbarInput, Snackbars, SpinBoxState, SpinInput, TableColumn, TableInput, TableState,
    TextMenuInput, TextMenuState, TimeInput, TimePickerState, TreeInput, TreeRow, TreeState, ZoomInput, ZoomState,
    bar_chart, button, color_button, color_picker, column, date_picker, group_box, line_chart, muted, pie_chart, row,
    row_wrap, snackbar, sparkline, spinner, tabs, text_menu, time_picker,
};

/// How many copies the spin box of the Controls page allows.
pub const COPIES: std::ops::RangeInclusive<i64> = 1..=99;

pub const PAGES: [&str; 12] = [
    "Controls", "Pickers", "Data", "Chart", "Layout", "Dock", "Shapes", "States", "More", "Disabled", "Grid", "Marks",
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
    Amount(String),
    TextMenu(TextMenuInput),
    Volume(f64),
    Price(RangeInput),
    Date(DateInput),
    Time(TimeInput),
    Color(ColorInput),
    Accent(ColorButtonInput),
    Table(TableInput),
    CopyPlanet,
    ShowColumn(usize, bool),
    Tree(TreeInput),
    Split(f32),
    /// The note of a pane of the split view.
    Pane(usize, String),
    Fruit(DropdownInput),
    Country(ComboInput),
    Dock(DockInput),
    Menu(MenuBarInput),
    Snack(SnackbarInput),
    Zoom(ZoomInput),
    Grid(GridInput),
    Mark(MarkMsg),
    OpenPalette,
    Palette(PaletteInput),
    /// Shows or closes the list of keyboard shortcuts.
    Shortcuts(bool),
    /// A control of the States page was used: that page only shows.
    Shown,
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
    pub amount: String,
    pub text_menu: TextMenuState,
    pub volume: f64,
    pub price: RangeState,
    pub date: DatePickerState,
    pub time: TimePickerState,
    pub color: ColorPickerState,
    pub accent: ColorButtonState,
    pub table: TableState,
    pub folders: Vec<Folder>,
    pub tree: TreeState,
    pub tree_rows: Vec<TreeRow>,
    pub split: f32,
    pub panes: [String; 2],
    pub fruit: DropdownState,
    fruits: OptionSections,
    pub country: ComboState,
    countries: ComboOptions,
    pub dock: DockState,
    pub menu: MenuBarState,
    pub snacks: Snackbars,
    pub zoom: ZoomState,
    pub grid: GridState,
    pub marks: Marks,
    pub palette: PaletteState,
    pub shortcuts_shown: bool,
    /// The count a reset took away, back on the snack's Undo.
    pub reset_from: u32,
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
            amount: "12.50".to_owned(),
            volume: 40.0,
            price: RangeState::new(20.0, 65.0),
            date: DatePickerState::new(today),
            time: TimePickerState::default(),
            color: ColorPickerState::new(Color::rgb(0, 229, 255)),
            text_menu: TextMenuState::default(),
            accent: ColorButtonState::new(Color::rgb(142, 36, 170)),
            table: TableState::new(vec![
                TableColumn::new("planet", "Planet", 120.0),
                TableColumn::new("moons", "Moons", 80.0),
                TableColumn::new("day", "Day (h)", 90.0),
            ]),
            folders: data_page::folders(),
            tree: TreeState::default(),
            tree_rows: Vec::new(),
            split: 260.0,
            panes: Default::default(),
            fruit: DropdownState {
                open: false,
                selected: Some(0),
                ..DropdownState::default()
            },
            fruits: baskets::fruit_by_kind(),
            country: ComboState::new("Poland"),
            countries: countries::countries(),
            dock: first_dock(),
            menu: MenuBarState::default(),
            snacks: Snackbars::new("snacks"),
            zoom: ZoomState::default(),
            grid: GridState::default(),
            marks: Marks::default(),
            palette: PaletteState::default(),
            shortcuts_shown: false,
            reset_from: 0,
        };
        gallery.tree.expanded.insert(OPEN_FOLDER.to_owned());
        gallery.flatten();
        gallery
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
                        .year_arrows()
                        .week_numbers()
                        .days_around()
                        .build(Msg::Date),
                    color_picker(cx, "color", "Color", &self.color, Msg::Color),
                    time_picker(cx, "time", "Time", self.time.time)
                        .max_width(fit::width(cx, f32::INFINITY))
                        .build(Msg::Time),
                    color_button(cx, "accent", "Accent color", &self.accent, Msg::Accent),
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
        row_wrap(cx, "themes", Space::Sm, buttons)
    }

    fn chart(cx: &ViewCx) -> Vec<Element<Msg>> {
        let wave = |phase: f64| {
            (0..=60)
                .map(|i| (f64::from(i), 50.0 + 40.0 * (f64::from(i) / 8.0 + phase).sin()))
                .collect()
        };
        let disk = [
            ("Video", 212.0, color::ACCENT),
            ("Pictures", 96.0, color::SUCCESS),
            ("Music", 41.5, color::WARNING),
            ("Other", 18.0, color::DANGER),
        ]
        .map(|(label, value, color)| Slice::new(label, value, color));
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
            )
            .build(),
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
            row(
                cx,
                "load",
                Space::Md,
                [
                    muted("load-label", "A sparkline"),
                    sparkline(
                        "load-line",
                        "Load",
                        wave(1.0).into_iter().map(|(_, value)| value),
                        color::SUCCESS,
                        None,
                    )
                    .width(120.0)
                    .height(28.0),
                ],
            ),
            row_wrap(
                cx,
                "shares",
                Space::Xl,
                [("disk", "Disk", 0.0), ("ring", "Disk as a ring", 0.62)]
                    .map(|(key, name, hole)| pie_chart(cx, key, name, &disk, 150.0, hole)),
            ),
        ]
    }
}

/// A page of fixed-size boards: on a screen narrower than they are, a drag moves them sideways instead of cutting them
/// off.
fn sideways(cx: &ViewCx, page: Vec<Element<Msg>>) -> Vec<Element<Msg>> {
    vec![
        Element::container("sideways")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: cx.space(Space::Md),
                align_items: Align::Start,
                overflow_x: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .drag_scrolls(None)
            .with_children(page),
    ]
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
            Msg::TextMenu(input) => return self.text_menu.apply(input),
            Msg::Amount(amount) => self.amount = amount,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Price(input) => drop(self.price.apply(input)),
            Msg::Date(input) => drop(self.date.apply(input)),
            Msg::Time(input) => self.time.apply(input),
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Accent(input) => drop(self.accent.apply(input)),
            Msg::Table(input) => drop(self.table.apply(input)),
            Msg::CopyPlanet => return self.copy_planet(),
            Msg::ShowColumn(column, shown) => self.table.show(column, shown),
            Msg::Tree(input) => {
                self.tree.apply(input, &self.tree_rows);
                self.flatten();
            }
            Msg::Split(size) => self.split = size,
            Msg::Pane(side, text) => {
                if let Some(note) = self.panes.get_mut(side) {
                    *note = text;
                }
            }
            Msg::Fruit(input) => drop(self.fruit.apply(input, self.fruits.labels())),
            Msg::Country(input) => drop(self.country.apply(input, &self.countries)),
            Msg::Dock(input) => self.dock.apply(input),
            Msg::Menu(input) => {
                if let Some((1, item)) = self.menu.apply(input, menus(&self.dock).len()) {
                    pick_view(&mut self.dock, item);
                }
            }
            Msg::Zoom(input) => self.zoom.apply(input),
            Msg::Grid(input) => self.grid.apply(input),
            Msg::Mark(msg) => return self.marks.update(msg),
            Msg::OpenPalette => self.palette.open(),
            Msg::Shortcuts(shown) => self.shortcuts_shown = shown,
            Msg::Palette(input) => {
                if let Some(msg) = self.palette_choice(input) {
                    return self.update(msg);
                }
            }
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
            11 => self.marks_page(cx),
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
                        tabs(cx, "pages", PAGES, self.page)
                            .fading_into(color::BACKGROUND)
                            .on_select(panel, Msg::Page),
                        Self::theme_bar(cx),
                    ]),
            )
            .with_children(snackbar(cx, &self.snacks, Msg::Snack))
            .with_children(text_menu(cx, "text-menu", &self.text_menu, Msg::TextMenu))
            .with_children(self.palette_view(cx))
            .with_children(self.shortcuts_view(cx))
            .with_children(Baskets::picture(cx))
            .on_shortcut(Self::shortcut)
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
