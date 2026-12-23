//! What a node takes from the one around it: an icon the color of the text it stands in, and a popup not the look of a
//! selected row it hangs on.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{ImageSource, Layer, State, Style, tokens::color};
use zelazo_scene::{MemoryAssets, Op, Rgba8Image};
use zelazo_test::Harness;
use zelazo_theme::Color;

struct Row {
    selected: bool,
}

impl App for Row {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<()> {
        let filled = |key: &'static str, foreground: Option<&'static str>| {
            Element::container(key).width(120.0).height(40.0).style(Style {
                fill: Some(color::SURFACE.into()),
                foreground: foreground.map(Into::into),
                ..Style::default()
            })
        };
        let icon = |key: &'static str, source: ImageSource| Element::image(key, source).width(16.0).height(16.0);
        let card = filled("card", None)
            .layer(Layer::Popup)
            .child(Element::text("card-text", "Card"));
        let row = filled("row", Some(color::DANGER))
            .state(State {
                selected: self.selected,
                ..State::default()
            })
            .child(Element::text("row-text", "Row"))
            .child(icon("mask", ImageSource::mask("gear")))
            .child(icon("picture", "photo".into()))
            .child(card);
        Element::container("root")
            .child(row)
            .child(icon("plain", ImageSource::mask("gear")))
            .child(Element::text("text", "Text"))
    }
}

fn harness(selected: bool) -> Harness<Row> {
    let image = Rgba8Image {
        width: 1,
        height: 1,
        data: vec![255; 4],
    };
    let assets = MemoryAssets::default().with("gear", image.clone()).with("photo", image);
    Harness::new(Row { selected }).size(300, 200).assets(assets)
}

fn color_of(h: &mut Harness<Row>, key: &str) -> Color {
    let (list, _) = h.display_list().expect("a frame");
    let found = list.commands.iter().find_map(|command| match &command.op {
        _ if command.key.as_str() != key => None,
        Op::Image { tint, .. } => Some(*tint),
        Op::Text { color, .. } | Op::Fill { color, .. } => Some(*color),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{key} paints nothing"))
}

#[test]
fn a_mask_takes_the_color_of_the_text_around_it_and_a_picture_keeps_its_own() {
    let mut h = harness(false);
    let around = color_of(&mut h, "row-text");
    assert_eq!(color_of(&mut h, "mask"), around);
    assert_eq!(color_of(&mut h, "picture"), Color::rgb(255, 255, 255));
    let text = color_of(&mut h, "text");
    assert_ne!(text, around);
    assert_eq!(
        color_of(&mut h, "plain"),
        text,
        "outside any color it is the default one of texts"
    );
    h.assert_clean();
}

#[test]
fn a_popup_of_a_selected_row_is_not_selected_itself() {
    let (mut plain, mut selected) = (harness(false), harness(true));
    assert_ne!(color_of(&mut selected, "row"), color_of(&mut plain, "row"));
    for key in ["card", "card-text"] {
        assert_eq!(color_of(&mut selected, key), color_of(&mut plain, key), "{key}");
    }
}
