use std::time::Duration;

use zelazo_app::{Element, Space, Task, ViewCx};
use zelazo_ir::{
    CheckState, Edges, LayoutStyle, Style, TextOverflow,
    tokens::{color, radius},
};
use zelazo_widgets::{ElementExt, button, checkbox, collapsing, column, label, muted, row_wrap, slider, text_input};

use super::misc_parts::{BoxSettings, Repaint, Tree, path_key};

const SECTIONS: [Section; 9] = [
    Section::Label,
    Section::Widgets,
    Section::Checkboxes,
    Section::Columns,
    Section::Tree,
    Section::Circles,
    Section::Boxes,
    Section::Header,
    Section::Repaint,
];
const CHECKLIST: usize = 3;
const FRAME: Duration = Duration::from_millis(16);
const BOX_OPACITY_PERCENT: u8 = 50;
const CIRCLES: usize = 40;
const MAX_COLUMNS: usize = 10;
const LONG_LABEL: &str = "Labels containing long text can be set to elide the text that doesn't fit on a single line. When hovered, the label will show the full text.";
const COLORED: &str = "Text can have color and tooltips.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Label,
    Widgets,
    Checkboxes,
    Columns,
    Tree,
    Circles,
    Boxes,
    Header,
    Repaint,
}

impl Section {
    const fn key(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Widgets => "widgets",
            Self::Checkboxes => "checkboxes",
            Self::Columns => "columns",
            Self::Tree => "tree",
            Self::Circles => "circles",
            Self::Boxes => "boxes",
            Self::Header => "header",
            Self::Repaint => "repaint",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Label => "Label",
            Self::Widgets => "Misc widgets",
            Self::Checkboxes => "Checkboxes",
            Self::Columns => "Columns",
            Self::Tree => "Tree",
            Self::Circles => "Many circles of different sizes",
            Self::Boxes => "Test box rendering",
            Self::Header => "Custom Collapsing Header",
            Self::Repaint => "Repaint",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Toggle(Section),
    Angle(f64),
    Password(String),
    All(bool),
    Item(usize, bool),
    Columns(f64),
    DeleteColumn,
    TreeToggle(Vec<usize>),
    TreeAdd(Vec<usize>),
    TreeDelete(Vec<usize>),
    BoxWidth(f64),
    BoxHeight(f64),
    BoxRadius(f64),
    BoxStroke(f64),
    BoxCount(f64),
    Selected(bool),
    Inner,
    Continuous(bool),
    After(bool),
    Delay(f64),
    Tick,
    ResetTicks,
}

pub struct State {
    open: [bool; SECTIONS.len()],
    angle: f64,
    password: String,
    checklist: [bool; CHECKLIST],
    columns: usize,
    tree: Tree,
    boxes: BoxSettings,
    selected: bool,
    inner_open: bool,
    repaint: Repaint,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: [true, false, false, false, false, false, false, false, false],
            angle: 120.0,
            password: "hunter2".to_owned(),
            checklist: [false; CHECKLIST],
            columns: 3,
            tree: Tree::demo(),
            boxes: BoxSettings {
                width: 64.0,
                height: 32.0,
                radius: 5.0,
                stroke: 2.0,
                count: 1,
            },
            selected: true,
            inner_open: false,
            repaint: Repaint {
                ticks: 0,
                continuous: false,
                after: false,
                delay: 1.0,
                ticking: false,
            },
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Toggle(section) => {
                if let Some(open) = SECTIONS
                    .iter()
                    .position(|&s| s == section)
                    .and_then(|at| self.open.get_mut(at))
                {
                    *open = !*open;
                }
            }
            Msg::Angle(angle) => self.angle = angle,
            Msg::Password(password) => self.password = password,
            Msg::All(checked) => self.checklist = [checked; CHECKLIST],
            Msg::Item(index, checked) => {
                if let Some(item) = self.checklist.get_mut(index) {
                    *item = checked;
                }
            }
            Msg::Columns(columns) => self.columns = (columns as usize).clamp(1, MAX_COLUMNS),
            Msg::DeleteColumn => self.columns = self.columns.saturating_sub(1).max(1),
            Msg::TreeToggle(path) => {
                if let Some(tree) = self.tree.at(&path) {
                    tree.open = !tree.open;
                }
            }
            Msg::TreeAdd(path) => {
                if let Some(tree) = self.tree.at(&path) {
                    tree.children.push(Tree::default());
                }
            }
            Msg::TreeDelete(path) => {
                if let Some((&last, parent)) = path.split_last()
                    && let Some(tree) = self.tree.at(parent).filter(|tree| last < tree.children.len())
                {
                    tree.children.remove(last);
                }
            }
            Msg::BoxWidth(width) => self.boxes.width = width as f32,
            Msg::BoxHeight(height) => self.boxes.height = height as f32,
            Msg::BoxRadius(radius) => self.boxes.radius = radius as f32,
            Msg::BoxStroke(stroke) => self.boxes.stroke = stroke as f32,
            Msg::BoxCount(count) => self.boxes.count = count as usize,
            Msg::Selected(selected) => self.selected = selected,
            Msg::Inner => self.inner_open = !self.inner_open,
            Msg::Continuous(on) => {
                self.repaint.continuous = on;
                return self.repaint_start();
            }
            Msg::After(on) => {
                self.repaint.after = on;
                return self.repaint_start();
            }
            Msg::Delay(delay) => self.repaint.delay = delay,
            Msg::Tick => {
                self.repaint.ticks += 1;
                self.repaint.ticking = false;
                return self.repaint_start();
            }
            Msg::ResetTicks => self.repaint.ticks = 0,
        }
        Task::none()
    }

    /// Asks for the next tick while the options want repainting and none is on its way.
    fn repaint_start(&mut self) -> Task<Msg> {
        let repaint = &mut self.repaint;
        if repaint.ticking || !(repaint.continuous || repaint.after) {
            return Task::none();
        }
        repaint.ticking = true;
        let wait = if repaint.continuous {
            FRAME
        } else {
            Duration::from_secs_f64(repaint.delay)
        };
        Task::after(wait, Msg::Tick)
    }

    fn is_open(&self, section: Section) -> bool {
        SECTIONS
            .iter()
            .position(|&s| s == section)
            .and_then(|at| self.open.get(at))
            .copied()
            .unwrap_or(false)
    }

    fn tree_view(cx: &ViewCx, tree: &Tree, path: &[usize]) -> Element<Msg> {
        let key = path_key("misc-tree", path);
        let name = if path.is_empty() {
            "root".to_owned()
        } else {
            format!("child #{}", path.last().copied().unwrap_or(0))
        };
        let open = tree.open;
        collapsing(cx, &key, &name, open, Msg::TreeToggle(path.to_vec()), || {
            let mut children = Vec::new();
            if !path.is_empty() {
                children.push(
                    button(cx, format!("{key}-delete"), "delete")
                        .danger()
                        .on_press(Msg::TreeDelete(path.to_vec())),
                );
            }
            for (index, child) in tree.children.iter().enumerate() {
                let mut at = path.to_vec();
                at.push(index);
                children.push(Self::tree_view(cx, child, &at));
            }
            children.push(button(cx, format!("{key}-add"), "+").on_press(Msg::TreeAdd(path.to_vec())));
            column(cx, &format!("{key}-children"), Space::Xs, children)
        })
    }

    fn body(&self, cx: &ViewCx, section: Section) -> Element<Msg> {
        match section {
            Section::Label => {
                let colored = label("misc-colored", COLORED).style(
                    Style::default()
                        .text_color(0.."Text can have".len(), color::SUCCESS)
                        .text_color("Text can have ".len().."Text can have color".len(), color::INFO),
                );
                let long = label("misc-long", LONG_LABEL).style(Style::default().text_overflow(TextOverflow::Ellipsis));
                column(cx, "misc-label", Space::Xs, [colored, long])
            }
            Section::Widgets => column(
                cx,
                "misc-widgets",
                Space::Sm,
                [
                    row_wrap(
                        cx,
                        "misc-angle-row",
                        Space::Sm,
                        [
                            label("misc-angle-label", "An angle:"),
                            slider("misc-angle", "Angle", self.angle, 0.0..=360.0)
                                .width(160.0)
                                .on_change(Msg::Angle),
                            muted("misc-angle-tau", format!("= {:.3} tau", self.angle / 360.0)),
                        ],
                    ),
                    row_wrap(
                        cx,
                        "misc-password-row",
                        Space::Sm,
                        [
                            label("misc-password-label", "Password:"),
                            text_input(cx, "misc-password", "Password", self.password.clone())
                                .masked(true)
                                .build()
                                .on_input(Msg::Password),
                        ],
                    ),
                ],
            ),
            Section::Checkboxes => {
                let all = CheckState::of_all(self.checklist);
                let items = self.checklist.iter().enumerate().map(|(index, &checked)| {
                    checkbox(
                        cx,
                        &format!("misc-item-{index}"),
                        format!("Item {}", index + 1),
                        checked,
                    )
                    .on_toggle(move |checked| Msg::Item(index, checked))
                });
                column(
                    cx,
                    "misc-checkboxes",
                    Space::Xs,
                    [checkbox(cx, "misc-all", "Check/uncheck all", all).on_toggle(Msg::All)]
                        .into_iter()
                        .chain(items),
                )
            }
            Section::Columns => {
                let cells = (0..self.columns).map(|index| {
                    let mut cell = vec![label(
                        &format!("misc-col-{index}-text"),
                        format!("Column {} out of {}", index + 1, self.columns),
                    )];
                    if index + 1 == self.columns {
                        cell.push(button(cx, "misc-col-delete", "Delete this").on_press(Msg::DeleteColumn));
                    }
                    column(cx, &format!("misc-col-{index}"), Space::Xs, cell)
                });
                column(
                    cx,
                    "misc-columns",
                    Space::Sm,
                    [
                        slider(
                            "misc-columns-count",
                            "Columns",
                            self.columns as f64,
                            1.0..=MAX_COLUMNS as f64,
                        )
                        .step(1.0)
                        .width(200.0)
                        .on_change(Msg::Columns),
                        row_wrap(cx, "misc-columns-row", Space::Md, cells),
                    ],
                )
            }
            Section::Tree => Self::tree_view(cx, &self.tree, &[]),
            Section::Boxes => {
                let boxes = self.boxes;
                let slide = |key: &str, name: &str, value: f32, max: f64, map: fn(f64) -> Msg| {
                    slider(key, name, f64::from(value), 0.0..=max)
                        .width(220.0)
                        .on_change(map)
                };
                let cells = (0..boxes.count).map(|index| {
                    Element::container(format!("misc-box-{index}"))
                        .layout(LayoutStyle {
                            size: zelazo_ir::Size {
                                width: zelazo_ir::Dimension::Px(boxes.width),
                                height: zelazo_ir::Dimension::Px(boxes.height),
                            },
                            shrink: 0.0,
                            ..LayoutStyle::default()
                        })
                        .style(
                            Style {
                                fill: Some(color::ON_SURFACE.into()),
                                border: Some(color::ON_SURFACE.into()),
                                radius: Some(boxes.radius.to_string().into()),
                                effects: zelazo_ir::Effects {
                                    opacity: Some(BOX_OPACITY_PERCENT),
                                    ..zelazo_ir::Effects::default()
                                }
                                .into(),
                                ..Style::default()
                            }
                            .border_width(boxes.stroke),
                        )
                });
                column(
                    cx,
                    "misc-boxes",
                    Space::Xs,
                    [
                        slide("misc-box-width", "width", boxes.width, 500.0, Msg::BoxWidth),
                        slide("misc-box-height", "height", boxes.height, 500.0, Msg::BoxHeight),
                        slide("misc-box-radius", "corner_radius", boxes.radius, 50.0, Msg::BoxRadius),
                        slide("misc-box-stroke", "stroke_width", boxes.stroke, 10.0, Msg::BoxStroke),
                        slide("misc-box-count", "num_boxes", boxes.count as f32, 8.0, Msg::BoxCount),
                        row_wrap(cx, "misc-box-row", Space::Xs, cells),
                    ],
                )
            }
            Section::Header => column(
                cx,
                "misc-header",
                Space::Xs,
                [
                    label(
                        "misc-header-note",
                        "Example of a collapsing header with a custom header:",
                    ),
                    row_wrap(
                        cx,
                        "misc-header-custom",
                        Space::Sm,
                        [
                            checkbox(cx, "misc-selected", "Click to select/unselect", self.selected)
                                .on_toggle(Msg::Selected),
                            label("misc-header-body", "The body is always custom"),
                        ],
                    ),
                    collapsing(
                        cx,
                        "misc-inner",
                        "Normal collapsing header for comparison",
                        self.inner_open,
                        Msg::Inner,
                        || label("misc-inner-text", "Nothing exciting here"),
                    ),
                ],
            ),
            Section::Repaint => {
                let repaint = self.repaint;
                column(
                    cx,
                    "misc-repaint",
                    Space::Xs,
                    [
                        label(
                            "misc-repaint-note",
                            "Timed updates: each tick is a message from a task, not a polled frame.",
                        ),
                        row_wrap(
                            cx,
                            "misc-repaint-count",
                            Space::Sm,
                            [
                                button(cx, "misc-ticks-reset", "Reset counts").on_press(Msg::ResetTicks),
                                label("misc-ticks", format!("ticks: {}", repaint.ticks)),
                            ],
                        ),
                        checkbox(
                            cx,
                            "misc-continuous",
                            "Repaint continuously (every frame)",
                            repaint.continuous,
                        )
                        .on_toggle(Msg::Continuous),
                        checkbox(cx, "misc-after", "Repaint after a delay", repaint.after).on_toggle(Msg::After),
                        slider("misc-delay", "delay (s)", repaint.delay, 0.1..=5.0)
                            .width(220.0)
                            .on_change(Msg::Delay),
                    ],
                )
            }
            Section::Circles => {
                let circles = (0..CIRCLES).map(|index| {
                    let size = 5.0 + index as f32;
                    Element::container(format!("misc-circle-{index}"))
                        .layout(LayoutStyle {
                            size: zelazo_ir::Size {
                                width: zelazo_ir::Dimension::Px(size),
                                height: zelazo_ir::Dimension::Px(size),
                            },
                            shrink: 0.0,
                            ..LayoutStyle::default()
                        })
                        .style(Style {
                            fill: Some(color::ON_SURFACE.into()),
                            radius: Some(radius::FULL.into()),
                            ..Style::default()
                        })
                });
                Element::container("misc-circles")
                    .layout(LayoutStyle {
                        wrap: true,
                        gap: 4.0,
                        align_items: zelazo_ir::Align::Center,
                        padding: Edges::all(0.0),
                        ..LayoutStyle::default()
                    })
                    .with_children(circles)
            }
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let sections = SECTIONS.iter().map(|&section| {
            collapsing(
                cx,
                &format!("misc-sec-{}", section.key()),
                section.title(),
                self.is_open(section),
                Msg::Toggle(section),
                || self.body(cx, section),
            )
        });
        column(cx, "misc", Space::Sm, sections)
    }
}
