use zelazo_app::{App, ClipboardData, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{button, column};

#[derive(Clone, Debug)]
enum Msg {
    Paste,
    Pasted(Option<ClipboardData>),
    Copy,
}

#[derive(Default)]
struct Pictures {
    pasted: Vec<Option<ClipboardData>>,
}

impl App for Pictures {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Paste => Task::read_clipboard_data(["image/png", "image/jpeg"], Msg::Pasted),
            Msg::Copy => Task::copy_data_to_clipboard([
                ClipboardData::new("image/png", [1, 2, 3]),
                ClipboardData::text("a picture"),
            ]),
            Msg::Pasted(data) => {
                self.pasted.push(data);
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        column(
            cx,
            "root",
            Space::Md,
            [button(cx, "paste", "Paste").on_press(Msg::Paste)],
        )
    }
}

#[test]
fn a_picture_on_the_clipboard_is_read_in_a_wanted_type_and_nothing_else_is() {
    let mut h = Harness::new(Pictures::default()).size(200, 100);
    h.click("paste").unwrap();
    h.set_clipboard_data("image/jpeg", vec![0xff, 0xd8]);
    h.click("paste").unwrap();
    h.set_clipboard_data("image/bmp", vec![b'B', b'M']);
    h.click("paste").unwrap();
    h.settle();
    let jpeg = ClipboardData {
        mime: "image/jpeg".to_owned(),
        bytes: vec![0xff, 0xd8],
    };
    assert_eq!(h.app().pasted, [None, Some(jpeg), None]);
}

#[test]
fn content_copied_in_two_formats_replaces_what_was_there_and_pastes_as_either() {
    let mut h = Harness::new(Pictures::default()).size(200, 100);
    h.set_clipboard("old");
    h.send(Msg::Copy);
    assert_eq!(h.clipboard_data("image/png"), Some(vec![1, 2, 3]));
    assert_eq!(h.clipboard().as_deref(), Some("a picture"));
    h.click("paste").unwrap();
    h.settle();
    assert_eq!(h.app().pasted, [Some(ClipboardData::new("image/png", [1, 2, 3]))]);
    h.set_clipboard("new");
    assert_eq!(
        h.clipboard_data("image/png"),
        None,
        "a copied text takes the picture's place"
    );
}
