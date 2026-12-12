use zelazo_app::{App, Element, Space, Task, ViewCx, WindowPicture};
use zelazo_test::Harness;
use zelazo_widgets::{button, column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    PrintScreen,
    Printed(WindowPicture),
    Forget,
}

struct Screen {
    menu_open: bool,
    picture: Option<WindowPicture>,
}

impl App for Screen {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::PrintScreen => {
                self.menu_open = false;
                Task::window_picture(Msg::Printed)
            }
            Msg::Printed(picture) => {
                self.picture = Some(picture);
                Task::none()
            }
            Msg::Forget => {
                self.picture = None;
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = vec![label("title", "Patient")];
        if self.menu_open {
            rows.push(button(cx, "print", "Print screen").on_press(Msg::PrintScreen));
        }
        if let Some(picture) = &self.picture {
            rows.push(label("saved", format!("{}x{}", picture.width, picture.height)));
            rows.push(button(cx, "forget", "Forget").on_press(Msg::Forget));
        }
        column(cx, "root", Space::Md, rows)
    }
}

#[test]
fn the_picture_is_the_frame_drawn_after_the_update_that_asked_for_it() {
    let mut ui = Harness::new(Screen {
        menu_open: true,
        picture: None,
    })
    .size(320, 240);
    let with_menu = ui.frame().unwrap().data().to_vec();
    ui.click("print").unwrap();
    assert_eq!(
        ui.text("saved").unwrap(),
        "320x240",
        "the answer is on screen without another event"
    );
    let picture = ui.runtime().app().picture.clone().unwrap();
    assert_eq!(picture.rgba.len(), 320 * 240 * 4);
    assert_ne!(
        &picture.rgba[..],
        &with_menu[..],
        "the menu the update closed is not in the picture"
    );
    ui.click("forget").unwrap();
    assert_eq!(
        &picture.rgba[..],
        ui.frame().unwrap().data(),
        "it is the screen without the menu and the answer"
    );
}

#[test]
fn a_mapped_task_still_gets_its_picture() {
    #[derive(Clone, Debug)]
    struct Outer(Msg);
    struct Wrapped(Screen);
    impl App for Wrapped {
        type Msg = Outer;

        fn update(&mut self, msg: Outer) -> Task<Outer> {
            self.0.update(msg.0).map(Outer)
        }

        fn view(&self, cx: &ViewCx) -> Element<Outer> {
            self.0.view(cx).map(Outer)
        }
    }
    let mut ui = Harness::new(Wrapped(Screen {
        menu_open: true,
        picture: None,
    }))
    .size(200, 100);
    ui.click("print").unwrap();
    assert_eq!(ui.text("saved").unwrap(), "200x100");
}
