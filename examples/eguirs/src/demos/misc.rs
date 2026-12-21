use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{
    Edges, LayoutStyle, Style, TextOverflow,
    tokens::{color, radius},
};
use zelazo_widgets::{ElementExt, button, checkbox, collapsing, column, label, muted, row_wrap, slider, text_input};

const SECTIONS: [Section; 6] = [
    Section::Label,
    Section::Widgets,
    Section::Checkboxes,
    Section::Columns,
    Section::Tree,
    Section::Circles,
];
const CHECKLIST: usize = 3;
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
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tree {
    open: bool,
    children: Vec<Self>,
}

impl Tree {
    fn demo() -> Self {
        let leaves = |count: usize| vec![Self::default(); count];
        Self {
            open: true,
            children: vec![
                Self {
                    children: leaves(4),
                    ..Self::default()
                },
                Self {
                    children: vec![
                        Self {
                            children: leaves(2),
                            ..Self::default()
                        };
                        3
                    ],
                    ..Self::default()
                },
            ],
        }
    }

    fn at(&mut self, path: &[usize]) -> Option<&mut Self> {
        path.iter().try_fold(self, |tree, &index| tree.children.get_mut(index))
    }
}

pub struct State {
    open: [bool; SECTIONS.len()],
    angle: f64,
    password: String,
    checklist: [bool; CHECKLIST],
    columns: usize,
    tree: Tree,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: [true, false, false, false, false, false],
            angle: 120.0,
            password: "hunter2".to_owned(),
            checklist: [false; CHECKLIST],
            columns: 3,
            tree: Tree::demo(),
        }
    }
}

fn path_key(prefix: &str, path: &[usize]) -> String {
    path.iter()
        .fold(prefix.to_owned(), |key, index| format!("{key}-{index}"))
}

impl State {
    pub fn update(&mut self, msg: Msg) {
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
        }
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
                let all = self.checklist.iter().all(|item| *item);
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
