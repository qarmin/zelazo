use crate::app::Message;
use iced::widget::{
    button, canvas, checkbox, column, combo_box, container, grid, image, keyed_column, markdown, mouse_area, opaque, pane_grid, pick_list, progress_bar, qr_code,
    radio, responsive, rich_text, row, rule, scrollable, sensor, slider, space, span, stack, svg, table, text, text_editor, text_input, toggler, tooltip, vertical_slider,
};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Theme, mouse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    A,
    B,
    C,
}

#[derive(Clone, Debug)]
pub enum G {
    Check(bool),
    Toggle(bool),
    Radio(Choice),
    Slider(f32),
    Slider2(f32),
    Text(String),
    Secure(String),
    Pick(&'static str),
    Combo(String),
    Tab(usize),
    Editor(text_editor::Action),
    PaneResize(pane_grid::ResizeEvent),
    PaneDrag(pane_grid::DragEvent),
    Modal(bool),
    Menu(Option<Point>),
    Link(markdown::Uri),
    Noop,
}

pub struct Gallery {
    pub check: bool,
    pub toggle: bool,
    pub radio: Option<Choice>,
    pub slider: f32,
    pub slider2: f32,
    pub text: String,
    pub secure: String,
    pub pick: Option<&'static str>,
    pub combo_state: combo_box::State<String>,
    pub combo: Option<String>,
    pub tab: usize,
    pub editor: text_editor::Content,
    pub panes: pane_grid::State<u8>,
    pub modal: bool,
    pub menu: Option<Point>,
    pub md: Vec<markdown::Item>,
    pub qr: qr_code::Data,
    pub img: image::Handle,
    pub bounds_seen: Option<Rectangle>,
}

impl Gallery {
    pub fn new() -> Self {
        let (mut panes, first) = pane_grid::State::new(0u8);
        if let Some((second, split)) = panes.split(pane_grid::Axis::Vertical, first, 1) {
            panes.resize(split, 0.4);
            panes.split(pane_grid::Axis::Horizontal, second, 2);
        }
        let pixels: Vec<u8> = (0..64 * 64).flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 4) as u8, 128, 255]).collect();
        Self {
            check: true,
            toggle: false,
            radio: Some(Choice::B),
            slider: 40.0,
            slider2: 70.0,
            text: "hello".into(),
            secure: "secret".into(),
            pick: Some("Beta"),
            combo_state: combo_box::State::new(vec!["Alpha".into(), "Bravo".into(), "Charlie".into(), "Delta".into()]),
            combo: None,
            tab: 0,
            editor: text_editor::Content::with_text("multi-line\ntext area\nwith selection"),
            panes,
            modal: false,
            menu: None,
            md: markdown::parse("# Markdown\nSome *emphasis*, **bold**, `code` and a [link](https://iced.rs).\n\n- item one\n- item two").collect(),
            qr: qr_code::Data::new("https://iced.rs").expect("qr"),
            img: image::Handle::from_rgba(64, 64, pixels),
            bounds_seen: None,
        }
    }

    pub fn update(&mut self, g: G) {
        match g {
            G::Check(v) => self.check = v,
            G::Toggle(v) => self.toggle = v,
            G::Radio(c) => self.radio = Some(c),
            G::Slider(v) => self.slider = v,
            G::Slider2(v) => self.slider2 = v,
            G::Text(s) => self.text = s,
            G::Secure(s) => self.secure = s,
            G::Pick(s) => self.pick = Some(s),
            G::Combo(s) => self.combo = Some(s),
            G::Tab(t) => self.tab = t,
            G::Editor(a) => self.editor.perform(a),
            G::PaneResize(e) => self.panes.resize(e.split, e.ratio),
            G::PaneDrag(pane_grid::DragEvent::Dropped { pane, target }) => self.panes.drop(pane, target),
            G::PaneDrag(_) => {}
            G::Modal(v) => self.modal = v,
            G::Menu(p) => self.menu = p,
            G::Link(_) | G::Noop => {}
        }
    }

    pub fn idle_view(&self) -> Element<'_, Message> {
        let left = column![
            text("Idle scenario: static form").size(22),
            row![button("Primary").on_press(g(G::Noop)), button("Secondary").style(button::secondary).on_press(g(G::Noop)), button("Disabled")].spacing(8),
            checkbox(self.check).label("Checkbox").on_toggle(|v| g(G::Check(v))),
            toggler(self.toggle).label("Toggler").on_toggle(|v| g(G::Toggle(v))),
            row![
                radio("A", Choice::A, self.radio, |c| g(G::Radio(c))),
                radio("B", Choice::B, self.radio, |c| g(G::Radio(c))),
                radio("C", Choice::C, self.radio, |c| g(G::Radio(c)))
            ]
            .spacing(12),
            slider(0.0..=100.0, self.slider, |v| g(G::Slider(v))),
            progress_bar(0.0..=100.0, self.slider2),
            text_input("text input", &self.text).on_input(|s| g(G::Text(s))),
            text_input("password", &self.secure).secure(true).on_input(|s| g(G::Secure(s))),
            pick_list(&["Alpha", "Beta", "Gamma"][..], self.pick, |s| g(G::Pick(s))),
            combo_box(&self.combo_state, "combo box", self.combo.as_ref(), |s| g(G::Combo(s))),
            text(format!("slider = {:.1}, text = {}", self.slider, self.text)),
            rule::horizontal(1),
            text("Selectable labels are not stock").size(12),
        ]
        .spacing(10)
        .padding(20)
        .width(500);
        left.into()
    }

    pub fn widgets_view(&self) -> Element<'_, Message> {
        let tabs = row((0..3).map(|i| {
            button(text(format!("Tab {i}"))).style(if self.tab == i { button::primary } else { button::secondary }).on_press(g(G::Tab(i))).into()
        }))
        .spacing(4);
        let plot = canvas(Plot).width(Length::Fill).height(120);
        let pane_view = pane_grid(&self.panes, |_, id, _| {
            pane_grid::Content::new(container(text(format!("pane {id}"))).padding(10).center(Length::Fill))
                .title_bar(pane_grid::TitleBar::new(text("title (drag me)")).padding(4))
        })
        .on_resize(6, |e| g(G::PaneResize(e)))
        .on_drag(|e| g(G::PaneDrag(e)))
        .height(160);
        let rows_data = vec![("alpha", 1.5), ("bravo", 22.25), ("charlie", 333.125)];
        let tbl = table(
            [
                table::column(text("name").font(iced::Font { weight: iced::font::Weight::Bold, ..crate::SANS }), |r: (&str, f64)| text(r.0)),
                table::column("value", |r: (&str, f64)| text(format!("{:.2}", r.1))).align_x(Alignment::End),
            ],
            rows_data,
        );
        let tree = column![
            text("v root"),
            row![space().width(16), text("v child A")],
            row![space().width(32), text("leaf 1")],
            row![space().width(32), text("leaf 2")],
            row![space().width(16), text("> child B")],
        ]
        .spacing(2);
        let ctx = mouse_area(container(text("right-click me (mouse_area)")).padding(12).style(container::bordered_box))
            .on_right_press(g(G::Menu(Some(Point::ORIGIN))))
            .on_press(g(G::Menu(None)));
        let menu: Element<'_, Message> = if self.menu.is_some() {
            container(column![button("Cut").on_press(g(G::Menu(None))), button("Copy").on_press(g(G::Menu(None))), button("Paste").on_press(g(G::Menu(None)))].spacing(2))
                .padding(4)
                .style(container::rounded_box)
                .into()
        } else {
            space().into()
        };
        let svg_bytes = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="28" fill="#4a90d9"/><path d="M16 34l10 10 22-24" stroke="white" stroke-width="6" fill="none"/></svg>"##;
        let spans = [span("rich ").color(Color::from_rgb(0.9, 0.4, 0.4)), span("text ").size(24), span("spans").underline(true)];
        let page = column![
            self.idle_view(),
            rule::horizontal(1),
            text("Tabs (hand-made), tree (hand-made), table (stock, not resizable)").size(12),
            tabs,
            text(format!("tab {} content", self.tab)),
            tree,
            tbl,
            text("pane_grid (split pane, drag, resize)").size(12),
            pane_view,
            text("vertical slider, tooltip, spinner/number input (must write)").size(12),
            row![
                vertical_slider(0.0..=100.0, self.slider2, |v| g(G::Slider2(v))).height(80),
                tooltip(button("hover me"), container(text("tooltip")).padding(6).style(container::dark), tooltip::Position::Top),
                button("-").on_press(g(G::Slider(self.slider - 1.0))),
                text(format!("{:.0}", self.slider)),
                button("+").on_press(g(G::Slider(self.slider + 1.0))),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            text("canvas plot, image, svg, qr code").size(12),
            plot,
            row![image(self.img.clone()).width(64).height(64), svg(svg::Handle::from_memory(svg_bytes.as_slice())).width(64).height(64), qr_code(&self.qr).cell_size(3)].spacing(16),
            text("text area (text_editor)").size(12),
            text_editor(&self.editor).on_action(|a| g(G::Editor(a))).height(100),
            text("markdown + rich text").size(12),
            markdown::view(&self.md, markdown::Settings::with_style(&Theme::Dark)).map(|u| g(G::Link(u))),
            rich_text::<(), Message, _, _>(spans),
            text("context menu via mouse_area, modal via stack + opaque").size(12),
            ctx,
            menu,
            button("open modal").on_press(g(G::Modal(true))),
            text("grid / keyed column / responsive / sensor").size(12),
            grid((0..6).map(|i| container(text(format!("cell {i}"))).padding(6).style(container::bordered_box).into())).columns(3).spacing(4),
            keyed_column((0..3).map(|i| (i, text(format!("keyed {i}")).into()))),
            responsive(|size| text(format!("responsive: {:.0}x{:.0}", size.width, size.height)).into()),
            sensor(text("sensor (fires on show)")).on_show(|_| g(G::Noop)),
        ]
        .spacing(10)
        .padding(20)
        .width(Length::Fill);
        let base = scrollable(page).width(Length::Fill).height(Length::Fill);
        if self.modal {
            let dialog = container(column![text("Modal dialog").size(20), text("Built with stack + opaque + mouse_area."), button("Close").on_press(g(G::Modal(false)))].spacing(10))
                .padding(20)
                .style(container::rounded_box);
            stack![base, opaque(mouse_area(container(opaque(dialog)).center(Length::Fill).style(|_| container::background(Color::from_rgba(0.0, 0.0, 0.0, 0.6)))).on_press(g(G::Modal(false))))].into()
        } else {
            base.into()
        }
    }
}

struct Plot;

impl canvas::Program<Message> for Plot {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let path = canvas::Path::new(|b| {
            b.move_to(Point::new(0.0, bounds.height / 2.0));
            for x in 0..bounds.width as i32 {
                let t = x as f32 / 40.0;
                b.line_to(Point::new(x as f32, bounds.height / 2.0 - t.sin() * 40.0));
            }
        });
        frame.stroke(&path, canvas::Stroke::default().with_color(Color::from_rgb(0.3, 0.8, 0.5)).with_width(2.0));
        vec![frame.into_geometry()]
    }
}

fn g(m: G) -> Message {
    Message::G(m)
}
