//! The tray: its menu follows the state, and a press of an item is a message.

use zelazo_app::{
    App, Element, Runtime, Task, TaskbarProgress, Tray, TrayError, TrayIcon, TrayItem, TrayItemSpec, TrayPress, ViewCx,
    WindowRequest,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Show,
    Mute(bool),
    Leave,
}

#[derive(Default)]
struct Player {
    muted: bool,
    left: bool,
}

impl App for Player {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Show => return Task::window(WindowRequest::Visible(true)),
            Msg::Mute(muted) => {
                self.muted = muted;
                return Task::window(WindowRequest::Progress(TaskbarProgress::Paused(0.5)));
            }
            Msg::Leave => self.left = true,
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        Element::container("player")
    }

    fn tray(&self) -> Option<Tray<Msg>> {
        (!self.left).then(|| {
            Tray::new("Player").on_click(Msg::Show).items([
                TrayItem::menu(
                    "Sound",
                    [TrayItem::action("mute", "Mute", Msg::Mute(!self.muted)).checked(self.muted)],
                ),
                TrayItem::Separator,
                TrayItem::action("update", "Update", Msg::Show).disabled(),
                TrayItem::action("quit", "Quit", Msg::Leave),
            ])
        })
    }
}

fn item(key: &str) -> TrayPress {
    TrayPress::Item(key.to_owned())
}

#[test]
fn an_item_of_a_submenu_sends_its_message_and_the_menu_follows_the_state() {
    let mut runtime = Runtime::with_inline_executor(Player::default());
    runtime.press_tray(&item("mute")).unwrap();
    let tray = runtime.tray().unwrap();
    let TrayItemSpec::Menu { items, .. } = &tray.items[0] else {
        panic!("{tray:?}");
    };
    assert!(matches!(
        items[0],
        TrayItemSpec::Action {
            checked: Some(true),
            ..
        }
    ));
    assert_eq!(
        runtime.take_window_requests(),
        [WindowRequest::Progress(TaskbarProgress::Paused(0.5))]
    );
}

#[test]
fn a_click_on_the_icon_is_a_message_of_its_own() {
    let mut runtime = Runtime::with_inline_executor(Player::default());
    runtime.press_tray(&TrayPress::Click).unwrap();
    assert_eq!(runtime.take_window_requests(), [WindowRequest::Visible(true)]);
}

#[test]
fn what_cannot_be_pressed_says_why() {
    let mut runtime = Runtime::with_inline_executor(Player::default());
    assert_eq!(
        runtime.press_tray(&item("update")),
        Err(TrayError::Disabled("update".to_owned()))
    );
    assert_eq!(
        runtime.press_tray(&item("none")),
        Err(TrayError::NoItem("none".to_owned()))
    );
    runtime.press_tray(&item("quit")).unwrap();
    assert_eq!(runtime.tray(), None);
    assert_eq!(runtime.press_tray(&item("quit")), Err(TrayError::NoTray));
}

#[test]
fn an_icon_needs_four_bytes_a_pixel() {
    assert!(TrayIcon::new(vec![0; 16], 2, 2).is_some());
    assert!(TrayIcon::new(vec![0; 15], 2, 2).is_none());
    assert!(TrayIcon::new(Vec::new(), 0, 0).is_none());
}
