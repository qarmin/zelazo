use std::path::PathBuf;

use zelazo_app::{App, DispatchError, Element, EventData, Runtime, Space, Task, ViewCx};
use zelazo_behavior::focus_order;
use zelazo_ir::{Interaction, Node, NodeKey, Size, Value};
use zelazo_layout::{Layout, Rect, layout_window};
use zelazo_raster_cpu::{CpuRenderer, Frame, PixelRect, compare};
use zelazo_scene::{NoAssets, Scene, build_scene_with};
use zelazo_text::{SharedText, TextMeasure};
use zelazo_theme::Theme;
use zelazo_widgets::{
    ElementExt, button, caption, card, checkbox, column, heading, muted, row, select_list, separator, spacer, switch,
    tabs, text_input,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Name(String),
    Submit(String),
    Agree(bool),
    Notify(bool),
    Dark(bool),
    Pick(usize),
    Tab(usize),
    Save,
}

#[derive(Default)]
struct Gallery {
    name: String,
    submitted: Option<String>,
    agree: bool,
    notify: bool,
    dark: bool,
    selected: Option<usize>,
    tab: usize,
    saves: u32,
}

impl App for Gallery {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Name(name) => self.name = name,
            Msg::Submit(text) => self.submitted = Some(text),
            Msg::Agree(value) => self.agree = value,
            Msg::Notify(value) => self.notify = value,
            Msg::Dark(value) => self.dark = value,
            Msg::Pick(index) => self.selected = Some(index),
            Msg::Tab(index) => self.tab = index,
            Msg::Save => self.saves += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let buttons = row(
            cx,
            "buttons",
            Space::Sm,
            [
                button(cx, "save", "Zapisz").on_press(Msg::Save),
                button(cx, "cancel", "Anuluj").secondary().on_press(Msg::Save),
                button(cx, "more", "Więcej").ghost().on_press(Msg::Save),
                spacer("buttons-gap"),
                button(cx, "locked", "Zablokowany").disabled(true).on_press(Msg::Save),
            ],
        );
        let form = column(
            cx,
            "form",
            Space::Md,
            [
                heading("title", "Galeria widgetów"),
                muted("hint", "Zażółć gęślą jaźń, 0123456789"),
                text_input(cx, "name", "Imię", self.name.clone())
                    .placeholder("Wpisz imię")
                    .build()
                    .on_input(Msg::Name)
                    .on_submit(|text| Msg::Submit(text.to_owned())),
                text_input(cx, "empty", "Puste pole", "")
                    .placeholder("Placeholder")
                    .build::<Msg>(),
                separator("rule"),
                checkbox(cx, "agree", "Zgadzam się", self.agree).on_toggle(Msg::Agree),
                checkbox(cx, "notify", "Powiadomienia", self.notify).on_toggle(Msg::Notify),
                switch(cx, "dark", "Tryb ciemny", self.dark).on_toggle(Msg::Dark),
                select_list(
                    cx,
                    "files",
                    "Pliki",
                    ["raport.txt", "zdjęcie.png", "notatki.md"],
                    self.selected,
                )
                .on_select(Msg::Pick),
                tabs(cx, "tabs", ["Ogólne", "Wygląd", "Info"], self.tab).on_select(
                    muted("tab-body", format!("Zawartość zakładki {}", self.tab + 1)),
                    Msg::Tab,
                ),
                caption("count", format!("Zapisano: {}", self.saves)),
                buttons,
            ],
        );
        let panel = card(cx, "panel", [form]);
        Element::container("root")
            .layout(zelazo_ir::LayoutStyle {
                direction: zelazo_ir::FlexDirection::Column,
                padding: zelazo_ir::Edges::all(cx.space(Space::Lg)),
                ..zelazo_ir::LayoutStyle::default()
            })
            .style(zelazo_ir::Style {
                fill: Some("color.background".into()),
                ..zelazo_ir::Style::default()
            })
            .child(panel)
    }
}

const WIDTH: u32 = 440;
const HEIGHT: u32 = 720;

struct Shot {
    frame: Frame,
    layout: Layout,
    scene: Scene,
}

fn shoot(node: &Node, theme: &Theme, interaction: &Interaction, text: &SharedText) -> Shot {
    let measure = TextMeasure::new(text.clone(), theme.clone());
    let layout = layout_window(
        node,
        Size {
            width: WIDTH as f32,
            height: HEIGHT as f32,
        },
        &measure,
    );
    let scene = build_scene_with(node, &layout, theme, interaction);
    let background = *theme.color.get("background").expect("background");
    let frame = CpuRenderer::new(text.clone())
        .render(&scene.list, WIDTH, HEIGHT, background, &NoAssets)
        .expect("valid size")
        .frame;
    Shot { frame, layout, scene }
}

fn key(name: &str) -> NodeKey {
    NodeKey::new(name)
}

fn rect_of(shot: &Shot, name: &str) -> Rect {
    shot.layout
        .get(&key(name))
        .unwrap_or_else(|| panic!("no node {name}"))
        .rect
}

fn inside(bounds: PixelRect, rect: Rect, margin: f32) -> bool {
    let (x, y, w, h) = (
        bounds.x as f32,
        bounds.y as f32,
        bounds.width as f32,
        bounds.height as f32,
    );
    x >= rect.x - margin && y >= rect.y - margin && x + w <= rect.right() + margin && y + h <= rect.bottom() + margin
}

fn hover(name: &str) -> Interaction {
    Interaction {
        hover: Some(key(name)),
        ..Interaction::default()
    }
}

#[test]
fn the_gallery_is_clean_at_every_stage_in_every_built_in_theme() {
    for theme in zelazo_theme::Builtin::ALL.iter().map(|which| Theme::builtin(*which)) {
        let runtime = Runtime::with_inline_executor(Gallery::default());
        assert!(
            runtime.view_diagnostics().is_empty(),
            "{:?}",
            runtime.view_diagnostics()
        );
        let problems = zelazo_ir::validate(&runtime.document());
        assert!(problems.is_empty(), "{problems:?}");
        let shot = shoot(runtime.node(), &theme, &Interaction::default(), &SharedText::new());
        assert!(shot.layout.diagnostics.is_empty(), "{:?}", shot.layout.diagnostics);
        assert!(
            shot.scene.diagnostics.is_empty(),
            "{} theme: {:?}",
            theme.name,
            shot.scene.diagnostics
        );
    }
}

#[test]
fn controls_have_the_sizes_the_design_asks_for() {
    let runtime = Runtime::with_inline_executor(Gallery::default());
    let shot = shoot(
        runtime.node(),
        &Theme::dark(),
        &Interaction::default(),
        &SharedText::new(),
    );
    for name in ["save", "cancel", "more", "locked", "name", "empty"] {
        assert!(
            rect_of(&shot, name).height >= 32.0,
            "{name} is {:?}",
            rect_of(&shot, name)
        );
    }
    let save = rect_of(&shot, "save");
    let label = rect_of(&shot, "save-label");
    assert!(
        (save.width - (label.width + 24.0)).abs() <= 1.0,
        "a button hugs its label plus 12px each side: {save:?} {label:?}"
    );
    assert_eq!(
        (rect_of(&shot, "agree-box").width, rect_of(&shot, "agree-box").height),
        (18.0, 18.0)
    );
    assert_eq!(
        (rect_of(&shot, "dark-track").width, rect_of(&shot, "dark-track").height),
        (36.0, 20.0)
    );
    for index in 0..3 {
        assert_eq!(rect_of(&shot, &format!("files-{index}")).height, 32.0);
    }
    assert!(
        rect_of(&shot, "buttons").right() <= rect_of(&shot, "panel").right(),
        "the row stays inside the card"
    );
    assert!(
        rect_of(&shot, "locked").x > rect_of(&shot, "more").right() + 20.0,
        "the spacer pushes the last button to the right"
    );
}

#[test]
fn hover_press_and_focus_change_only_their_own_control() {
    let text = SharedText::new();
    let runtime = Runtime::with_inline_executor(Gallery::default());
    let theme = Theme::dark();
    let idle = shoot(runtime.node(), &theme, &Interaction::default(), &text);
    let save = rect_of(&idle, "save");

    let hovered = shoot(runtime.node(), &theme, &hover("save"), &text);
    let hover_diff = compare(&idle.frame, &hovered.frame, 0).expect("same size");
    assert!(hover_diff.differing > 100, "{hover_diff:?}");
    assert!(
        inside(hover_diff.bounds.expect("changed"), save, 1.0),
        "hover touched {:?}, button is {save:?}",
        hover_diff.bounds
    );

    let pressed = Interaction {
        hover: Some(key("save")),
        pressed: Some(key("save")),
        ..Interaction::default()
    };
    let pressed_diff =
        compare(&hovered.frame, &shoot(runtime.node(), &theme, &pressed, &text).frame, 0).expect("same size");
    assert!(pressed_diff.differing > 100 && inside(pressed_diff.bounds.expect("changed"), save, 1.0));

    let focus = Interaction {
        focus: Some(key("name")),
        focus_visible: true,
        ..Interaction::default()
    };
    let focus_diff = compare(&idle.frame, &shoot(runtime.node(), &theme, &focus, &text).frame, 0).expect("same size");
    assert!(
        inside(focus_diff.bounds.expect("a ring appeared"), rect_of(&idle, "name"), 1.0),
        "{:?}",
        focus_diff.bounds
    );

    for quiet in ["locked", "title", "rule", "empty"] {
        let same = shoot(runtime.node(), &theme, &hover(quiet), &text);
        let change = compare(&idle.frame, &same.frame, 0).expect("same size");
        assert_eq!(
            change.differing, 0,
            "{quiet}: disabled, passive and handler-less nodes do not react ({change:?})"
        );
    }
}

#[test]
fn widgets_drive_the_application_through_their_handlers() {
    let mut runtime = Runtime::with_inline_executor(Gallery::default());
    runtime.dispatch(&key("agree"), &EventData::Press).unwrap();
    runtime.dispatch(&key("dark"), &EventData::Press).unwrap();
    assert!(runtime.app().agree && runtime.app().dark && !runtime.app().notify);
    runtime.dispatch(&key("agree"), &EventData::Press).unwrap();
    assert!(!runtime.app().agree, "pressing a checked box unchecks it");
    runtime.dispatch(&key("files-1"), &EventData::Press).unwrap();
    assert_eq!(runtime.app().selected, Some(1));
    assert!(
        runtime
            .node()
            .find(&key("files-1"))
            .is_some_and(|row| row.state.selected)
    );
    runtime
        .dispatch(&key("name"), &EventData::Change(Value::Text("Ola".into())))
        .unwrap();
    runtime
        .dispatch(&key("name"), &EventData::Submit("Ola".into()))
        .unwrap();
    assert_eq!(
        (runtime.app().name.as_str(), runtime.app().submitted.as_deref()),
        ("Ola", Some("Ola"))
    );
    runtime.dispatch(&key("save"), &EventData::Press).unwrap();
    assert_eq!(runtime.app().saves, 1);
    assert_eq!(
        runtime.dispatch(&key("locked"), &EventData::Press),
        Err(DispatchError::Disabled(key("locked")))
    );
    assert_eq!(
        runtime.dispatch(&key("empty"), &EventData::Change(Value::Text("x".into()))),
        Err(DispatchError::NoHandler {
            key: key("empty"),
            event: zelazo_ir::EventKind::Change
        })
    );
}

#[test]
fn tab_order_follows_the_page_and_skips_the_disabled_button() {
    let runtime = Runtime::with_inline_executor(Gallery::default());
    let order: Vec<String> = focus_order(runtime.node()).iter().map(ToString::to_string).collect();
    assert_eq!(
        order,
        [
            "name",
            "empty",
            "agree",
            "notify",
            "dark",
            "files-0",
            "files-1",
            "files-2",
            "tabs-tab-0",
            "tabs-tab-1",
            "tabs-tab-2",
            "save",
            "cancel",
            "more"
        ]
    );
}

#[test]
fn a_changed_theme_rebuilds_with_the_same_state_and_a_different_look() {
    let text = SharedText::new();
    let mut runtime = Runtime::with_inline_executor(Gallery::default());
    runtime.dispatch(&key("agree"), &EventData::Press).unwrap();
    let dark = shoot(runtime.node(), runtime.theme(), &Interaction::default(), &text);
    runtime.set_theme(Theme::light());
    let light = shoot(runtime.node(), runtime.theme(), &Interaction::default(), &text);
    assert!(runtime.app().agree);
    assert!(compare(&dark.frame, &light.frame, 0).expect("same size").percent() > 50.0);
    assert!(light.scene.diagnostics.is_empty());
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn check_golden(frame: &Frame, name: &str) {
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        frame.save_png(&golden(name)).expect("writable");
    }
    let stored = Frame::from_png(&std::fs::read(golden(name)).expect("stored screenshot")).expect("a PNG");
    let result = compare(frame, &stored, 0).expect("same size");
    assert!(
        result.is_identical(),
        "{name}: {} pixels differ at {:?}; run with UPDATE_GOLDEN=1 only for a deliberate visual change",
        result.differing,
        result.bounds
    );
}

#[test]
fn the_gallery_matches_its_stored_screenshots() {
    let text = SharedText::new();
    let mut runtime = Runtime::with_inline_executor(Gallery::default());
    runtime.dispatch(&key("agree"), &EventData::Press).unwrap();
    runtime.dispatch(&key("dark"), &EventData::Press).unwrap();
    runtime.dispatch(&key("files-1"), &EventData::Press).unwrap();
    runtime
        .dispatch(&key("name"), &EventData::Change(Value::Text("Ola".into())))
        .unwrap();
    let interaction = Interaction {
        hover: Some(key("cancel")),
        focus: Some(key("name")),
        focus_visible: true,
        ..Interaction::default()
    };
    check_golden(
        &shoot(runtime.node(), &Theme::dark(), &interaction, &text).frame,
        "gallery_dark.png",
    );
    runtime.set_theme(Theme::light());
    check_golden(
        &shoot(runtime.node(), &Theme::light(), &interaction, &text).frame,
        "gallery_light.png",
    );
}
