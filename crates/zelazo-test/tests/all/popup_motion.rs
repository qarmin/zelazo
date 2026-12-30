//! The stock popups fade in and out with `motion.quick`, and a menu fading out lets presses through to what is under
//! it.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size, Style};
use zelazo_scene::Op;
use zelazo_test::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Close,
    Pick(usize),
    Under,
}

#[derive(Default)]
struct Page {
    open: bool,
    seen: Vec<Msg>,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        self.open = match msg {
            Msg::Open => true,
            Msg::Close | Msg::Pick(_) => false,
            Msg::Under => self.open,
        };
        self.seen.push(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let under = Element::container("under")
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(200.0),
                    height: Dimension::Px(100.0),
                },
                ..LayoutStyle::default()
            })
            .style(Style {
                fill: Some("color.surface".into()),
                ..Style::default()
            })
            .on_press(Msg::Under);
        let mut root = Element::container("root").child(under);
        if self.open {
            let items = ["One".to_owned(), "Two".to_owned()];
            root = root.child(zelazo_widgets::context_menu(
                cx,
                "menu",
                (0.0, 0.0),
                &items,
                Msg::Pick,
                Msg::Close,
            ));
        }
        root
    }
}

fn menu_alpha(h: &mut Harness<Page>) -> Option<u8> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands.iter().find_map(|command| match &command.op {
        Op::Fill { color, .. } if command.key.as_str() == "menu" => Some(color.a),
        _ => None,
    })
}

#[test]
fn a_menu_fades_in_and_out_and_its_ghost_lets_presses_through() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    h.display_list().unwrap();
    h.send(Msg::Open);
    assert_eq!(menu_alpha(&mut h), Some(0), "it starts invisible");
    h.clock().advance(40);
    assert!(menu_alpha(&mut h).is_some_and(|alpha| alpha > 0 && alpha < 255));
    h.clock().advance(200);
    assert_eq!(menu_alpha(&mut h), Some(255));

    h.send(Msg::Close);
    assert_eq!(menu_alpha(&mut h), Some(255), "the closed menu is drawn where it was");
    h.clock().advance(40);
    assert!(
        menu_alpha(&mut h).is_some_and(|alpha| alpha > 0 && alpha < 255),
        "the closed menu fades out where it was"
    );
    assert_eq!(h.click((20.0, 20.0)).unwrap(), Some(Msg::Under));
    h.clock().advance(200);
    assert_eq!(menu_alpha(&mut h), None);
    assert_eq!(h.next_animation_ms(), None);
    h.assert_clean();
}

#[test]
fn waiting_until_still_shows_a_menu_opened_after_a_frame_whole() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    h.display_list().unwrap();
    h.send(Msg::Open);
    let seen = h.wait_still(zelazo_test::FRAME_MS, 1000).unwrap();
    assert!(seen.still && seen.elapsed_ms > 0, "{seen:?}");
    assert_eq!(menu_alpha(&mut h), Some(255));
    assert_eq!(h.next_animation_ms(), None);
}

#[test]
fn time_that_passes_right_after_a_message_is_time_of_the_entrance() {
    let mut h = Harness::new(Page::default()).size(300, 200);
    h.display_list().unwrap();
    h.send(Msg::Open);
    h.advance(400);
    assert_eq!(menu_alpha(&mut h), Some(255));
}
