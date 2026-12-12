//! A subtree in a theme of its own: a dark panel in a light window takes the dark colors, hover variants included,
//! keeps the window's sizes, and survives a change of the window's theme and the scene memory.

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Code, Dimension, LayoutStyle, Size, Style};
use zelazo_scene::{Op, Part};
use zelazo_test::Harness;
use zelazo_theme::{Color, Theme};
use zelazo_widgets::{button, column};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Panel(bool),
    Neon,
    Press,
}

struct Page {
    panel: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Panel(on) => self.panel = on,
            Msg::Neon => return Task::set_theme(Theme::neon()),
            Msg::Press => {}
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut children = vec![button(cx, "outside", "Outside").on_press(Msg::Press)];
        if self.panel {
            children.push(cx.themed(&Theme::dark(), |cx| {
                Element::container("panel")
                    .layout(LayoutStyle {
                        size: Size {
                            width: Dimension::Px(200.0),
                            height: Dimension::Px(80.0),
                        },
                        align_items: zelazo_ir::Align::Start,
                        ..LayoutStyle::default()
                    })
                    .style(Style {
                        fill: Some("color.surface".into()),
                        ..Style::default()
                    })
                    .child(button(cx, "inside", cx.theme().name.clone()).on_press(Msg::Press))
            }));
        }
        column(cx, "page", Space::Sm, children)
    }
}

fn fill(h: &mut Harness<Page>, key: &str) -> Color {
    let (list, _) = h.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { color, .. } if command.key.as_str() == key && command.part == Part::Fill => Some(color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{key} has no fill"))
}

#[test]
fn a_dark_panel_in_a_light_window_paints_in_dark_colors_and_keeps_them_through_theme_changes() {
    let (light, dark) = (Theme::light(), Theme::dark());
    let mut h = Harness::new(Page { panel: false }).size(300, 200).theme(light.clone());
    assert_eq!(fill(&mut h, "outside"), light.color["accent"]);
    h.send(Msg::Panel(true));
    assert_eq!(fill(&mut h, "panel"), dark.color["surface"]);
    assert_eq!(fill(&mut h, "inside"), dark.color["accent"]);
    assert_eq!(fill(&mut h, "outside"), light.color["accent"]);
    assert!(
        h.tree_json().unwrap().contains("\"dark\""),
        "the view inside reads the dark theme"
    );
    assert_eq!(
        h.rect("inside").unwrap().height,
        h.rect("outside").unwrap().height,
        "the window's sizes"
    );
    h.hover("inside").unwrap();
    assert_eq!(fill(&mut h, "inside"), dark.color["accent-hover"]);
    h.pointer_leave();
    h.send(Msg::Neon);
    assert_eq!(fill(&mut h, "outside"), Theme::neon().color["accent"]);
    assert_eq!(fill(&mut h, "inside"), dark.color["accent"], "the panel stays dark");
    h.send(Msg::Panel(false));
    h.send(Msg::Panel(true));
    assert_eq!(fill(&mut h, "panel"), dark.color["surface"]);
    h.assert_clean();
}

struct Stray;

impl App for Stray {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        Element::container("stray").style(Style::default().themed("nowhere"))
    }
}

#[test]
fn a_subtree_naming_a_theme_no_view_registered_is_warned_about() {
    let mut h = Harness::new(Stray).size(100, 100);
    let diagnostics = h.diagnostics().unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|problem| problem.code == Code::UnknownSubtreeTheme),
        "{diagnostics:?}"
    );
}
