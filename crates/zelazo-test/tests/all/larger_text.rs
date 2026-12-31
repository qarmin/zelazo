//! The stock widgets in the user's larger system text: their fixed heights and widths grow with it, and a press lands
//! on what is seen under it.

use zelazo_app::{App, Element, Key, KeyChord, Modifiers, Space, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_text_core::Editor;
use zelazo_theme::{Color, TextScale};
use zelazo_widgets::{
    Bar, CODE_ROW_HEIGHT, ColorInput, ColorPickerState, ComboInput, ComboOptions, ComboState, Date, DateInput,
    DatePickerState, DockInput, DockNode, DockState, DropdownInput, DropdownState, EditorInput, FloatingWindows,
    MenuItem, Series, SpinBoxState, SpinInput, Split, Time, TimeInput, TimePickerState, WindowInput, apply_input,
    bar_chart, code_editor, color_picker, column, combo_box, context_menu, date_picker, dock, dropdown,
    floating_windows, key_caps, line_chart, row, spin_box, stepper, time_picker,
};

const SIZES: [&str; 5] = ["Small", "Medium", "Large", "Huge", "Vast"];

#[derive(Clone, Debug)]
enum Msg {
    Size(DropdownInput),
    City(ComboInput),
    Day(DateInput),
    Time(TimeInput),
    Color(ColorInput),
    Count(SpinInput),
    Code(EditorInput),
    OpenMenu,
    Menu(usize),
    Step,
    Nothing,
}

struct Page {
    size: DropdownState,
    cities: ComboOptions,
    city: ComboState,
    day: DatePickerState,
    time: TimePickerState,
    color: ColorPickerState,
    count: SpinBoxState,
    editor: Editor,
    menu: bool,
    picked: Option<usize>,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Size(input) => drop(self.size.apply(input, &SIZES)),
            Msg::City(input) => drop(self.city.apply(input, &self.cities)),
            Msg::Day(input) => drop(self.day.apply(input)),
            Msg::Time(input) => self.time.apply(input),
            Msg::Color(input) => {
                self.color.apply(input);
            }
            Msg::Count(input) => drop(self.count.apply(input, &(0..=99), 1)),
            Msg::Code(input) => drop(apply_input(&mut self.editor, input)),
            Msg::OpenMenu => self.menu = true,
            Msg::Menu(index) => self.picked = Some(index),
            Msg::Step | Msg::Nothing => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let wave = (0..50).map(|x| (f64::from(x), f64::from(x % 7) * 1000.0)).collect();
        let left = column(
            cx,
            "left",
            Space::Md,
            [
                dropdown(cx, "size", "Size", &SIZES, &self.size, 200.0, Msg::Size),
                combo_box(cx, "city", "City", &self.cities, &self.city)
                    .width_chars(12)
                    .build(Msg::City),
                date_picker(cx, "day", "Day", self.day.shown)
                    .selected(self.day.selected)
                    .week_numbers()
                    .year_arrows()
                    .build(Msg::Day),
                time_picker(cx, "time", "Time", self.time.time).build(Msg::Time),
                spin_box(cx, "count", "Count", &self.count, 0..=99).build(Msg::Count),
            ],
        );
        let right = column(
            cx,
            "right",
            Space::Md,
            [
                stepper(cx, "steps", "Steps", ["One", "Two", "Three"], 1, |_| Msg::Step),
                color_picker(cx, "color", "Color", &self.color, Msg::Color),
                line_chart(
                    cx,
                    "load",
                    "Load",
                    &[Series::new("cpu", "color.accent", wave)],
                    480.0,
                    260.0,
                )
                .build(),
                bar_chart(
                    cx,
                    "bars",
                    "Bars",
                    &[Bar::new("Mon", 3.0), Bar::new("Tue", 12.0)],
                    "color.accent",
                    480.0,
                    200.0,
                ),
                key_caps(cx, "caps", KeyChord::new(Key::Enter, Modifiers::CTRL)),
                code_editor(cx, "code", "Code", &self.editor)
                    .height(200.0)
                    .build(Msg::Code),
            ],
        );
        let menu = self.menu.then(|| {
            let items = [MenuItem::new("Copy").shortcut("Ctrl+C"), MenuItem::new("Paste")];
            context_menu(cx, "menu", (600.0, 20.0), items, Msg::Menu, Msg::Nothing)
        });
        row(cx, "page", Space::Md, [left, right]).with_children(menu)
    }
}

fn page(scale: f32) -> Harness<Page> {
    let cities = ["Berlin", "Gdynia", "Lisbon", "Oslo", "Warsaw"];
    let mut harness = Harness::new(Page {
        size: DropdownState::default(),
        cities: ComboOptions::new(cities),
        city: ComboState::default(),
        day: DatePickerState::new(Date::new(2026, 11, 13).expect("a day")),
        time: TimePickerState::new(Time::new(8, 30).expect("a time")),
        color: ColorPickerState::new(Color::rgb(200, 100, 50)),
        count: SpinBoxState::new(42),
        editor: Editor::new("first\nsecond\nthird\nfourth"),
        menu: false,
        picked: None,
    })
    .size(1900, 2200);
    harness.set_text_scale(TextScale::new(scale).expect("a scale"));
    harness
}

fn middle(h: &mut Harness<Page>, key: &str) -> Selector {
    let rect = h.rect(key).expect(key);
    Selector::Point(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

const SCALES: [f32; 4] = [0.8, 1.0, 1.3, 2.0];

#[test]
fn no_text_leaves_the_box_a_widget_gives_it() {
    for scale in SCALES {
        let mut h = page(scale);
        h.assert_clean();
        for opened in ["size-trigger", "city-arrow"] {
            h.click(opened).unwrap();
            h.assert_clean();
            h.press_key(Key::Escape, Modifiers::NONE).unwrap();
        }
        h.send(Msg::OpenMenu);
        h.assert_clean();
    }
}

#[test]
fn a_press_picks_the_row_or_the_day_under_it() {
    for scale in SCALES {
        let mut h = page(scale);
        h.click("size-trigger").unwrap();
        let huge = middle(&mut h, "size-option-3");
        h.click(huge).unwrap();
        assert_eq!(h.app().size.selected, Some(3), "at {scale}");
        let last = middle(&mut h, "day-day-28");
        h.click(last).unwrap();
        assert_eq!(h.app().day.selected, Date::new(2026, 11, 28), "at {scale}");
        h.send(Msg::OpenMenu);
        let paste = middle(&mut h, "menu-item-1");
        h.click(paste).unwrap();
        assert_eq!(h.app().picked, Some(1), "at {scale}");
    }
}

#[test]
fn a_line_of_code_is_as_high_as_its_text_and_a_press_puts_the_caret_on_it() {
    let mut h = page(1.0);
    assert_eq!(h.rect("code-row-1").unwrap().height, CODE_ROW_HEIGHT);
    for scale in SCALES {
        let mut h = page(scale);
        let (row, text) = (h.rect("code-row-2").unwrap(), h.rect("code-line-2").unwrap());
        assert!(
            text.height <= row.height,
            "at {scale}: {} in {}",
            text.height,
            row.height
        );
        h.click(Selector::Point(text.x + 1.0, row.y + row.height / 2.0))
            .unwrap();
        let code = &h.app().editor;
        assert_eq!(code.selections().primary().head, "first\nsecond\n".len(), "at {scale}");
    }
}

#[derive(Clone, Debug)]
enum PanelMsg {
    Dock(DockInput),
    Window(WindowInput),
}

struct Panels {
    dock: DockState,
    windows: FloatingWindows,
}

impl App for Panels {
    type Msg = PanelMsg;

    fn update(&mut self, msg: PanelMsg) -> Task<PanelMsg> {
        match msg {
            PanelMsg::Dock(input) => self.dock.apply(input),
            PanelMsg::Window(input) => self.windows.apply(input),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<PanelMsg> {
        let body = |key: &str| Element::container(format!("{key}-body"));
        column(
            cx,
            "page",
            Space::Md,
            [
                dock(
                    cx,
                    "dock",
                    &self.dock,
                    (600.0, 300.0),
                    str::to_owned,
                    body,
                    PanelMsg::Dock,
                ),
                floating_windows(
                    cx,
                    "desk",
                    &self.windows,
                    (600.0, 300.0),
                    str::to_owned,
                    body,
                    PanelMsg::Window,
                ),
            ],
        )
    }
}

#[test]
fn the_titles_of_panels_and_windows_stay_in_their_bars() {
    for scale in SCALES {
        let split = DockNode::split(
            Split::Horizontal,
            0.5,
            DockNode::tabs(["files"]),
            DockNode::tabs(["main", "notes"]),
        );
        let mut windows = FloatingWindows::default();
        windows.open("tools", 300.0);
        let mut h = Harness::new(Panels {
            dock: DockState::new(split),
            windows,
        })
        .size(640, 680);
        h.set_text_scale(TextScale::new(scale).expect("a scale"));
        h.assert_clean();

        let main = h.rect("dock-tab-main").unwrap();
        let low_on_the_bar = Selector::Point(main.x + 2.0, main.bottom() - 2.0);
        h.drag("dock-tab-files", low_on_the_bar).unwrap();
        let joined = DockNode::tabs(["files", "main", "notes"]);
        assert_eq!(h.app().dock.root, joined, "at {scale}");
    }
}
