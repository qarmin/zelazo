use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, Edges, LayoutStyle, Overflow, Role, Size, Style};
use zelazo_test::{Harness, TreeDump};
use zelazo_widgets::{ElementExt, button, card, checkbox, column, heading, row, select_list, text_input};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Msg {
    Name(String),
    Submit(String),
    Agree(bool),
    Pick(usize),
    Save,
    Load,
    Loaded(u32),
    Scrolled(f64, f64),
}

#[derive(Default)]
pub(crate) struct Form {
    pub(crate) name: String,
    pub(crate) submitted: Vec<String>,
    pub(crate) agree: bool,
    pub(crate) selected: Option<usize>,
    pub(crate) saved: u32,
    pub(crate) loaded: Option<u32>,
    pub(crate) scrolled: (f64, f64),
}

impl App for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Submit(text) => self.submitted.push(text),
            Msg::Agree(value) => self.agree = value,
            Msg::Pick(index) => self.selected = Some(index),
            Msg::Save => self.saved += 1,
            Msg::Load => return Task::run(|| Msg::Loaded(7)),
            Msg::Loaded(value) => self.loaded = Some(value),
            Msg::Scrolled(x, y) => self.scrolled = (x, y),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let scroller = Element::new("scroller", Role::ScrollView)
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(60.0),
                },
                overflow_y: Overflow::Scroll,
                direction: zelazo_ir::FlexDirection::Column,
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .with_children((0..6).map(|i| {
                Element::text(format!("line{i}"), format!("Line {i}")).layout(LayoutStyle {
                    shrink: 0.0,
                    ..LayoutStyle::default()
                })
            }))
            .on_scroll(Msg::Scrolled);
        let form = column(
            cx,
            "form",
            Space::Md,
            [
                heading("title", "Ustawienia"),
                text_input(cx, "name", "Imię", self.name.clone())
                    .placeholder("Wpisz imię")
                    .build()
                    .on_input(Msg::Name)
                    .on_submit(|text| Msg::Submit(text.to_owned())),
                checkbox(cx, "agree", "Zgadzam się", self.agree).on_toggle(Msg::Agree),
                select_list(cx, "files", "Pliki", ["a.txt", "b.txt", "c.txt"], self.selected).on_select(Msg::Pick),
                scroller,
                row(
                    cx,
                    "buttons",
                    Space::Sm,
                    [
                        button(cx, "save", "Zapisz").on_press(Msg::Save),
                        button(cx, "load", "Wczytaj").secondary().on_press(Msg::Load),
                        button(cx, "locked", "Zablokowany").disabled(true).on_press(Msg::Save),
                    ],
                ),
            ],
        );
        Element::container("root")
            .layout(LayoutStyle {
                direction: zelazo_ir::FlexDirection::Column,
                padding: Edges::all(cx.space(Space::Lg)),
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.background".into()),
                ..Style::default()
            })
            .child(card(cx, "panel", [form]))
    }
}

pub(crate) fn harness() -> Harness<Form> {
    Harness::new(Form::default()).size(400, 520)
}

pub(crate) fn node<'a>(tree: &'a TreeDump, key: &str) -> &'a zelazo_test::TreeNode {
    tree.nodes
        .iter()
        .find(|n| n.key.as_str() == key)
        .unwrap_or_else(|| panic!("no node {key}"))
}
