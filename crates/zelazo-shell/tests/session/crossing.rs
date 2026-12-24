//! The pointer on its way into an open submenu, in a window that wakes when it stops.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_protocol::Server;
use zelazo_shell::Session;
use zelazo_test::Harness;
use zelazo_widgets::{MenuInput, MenuItem, nested_menu};

#[derive(Default)]
struct Menu {
    open: Vec<usize>,
}

impl App for Menu {
    type Msg = MenuInput;

    fn update(&mut self, msg: MenuInput) -> Task<MenuInput> {
        if let MenuInput::Open(path) = msg {
            self.open = path;
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<MenuInput> {
        let items = [
            MenuItem::new("Sort by").submenu(["Name", "Size"]),
            MenuItem::new("Delete"),
        ];
        let menu = nested_menu(cx, "menu", (20.0, 20.0), &items, &self.open, |input| input);
        Element::container("root").child(menu)
    }
}

#[test]
fn a_pointer_that_stops_on_its_way_into_a_submenu_hovers_what_it_is_on() {
    let mut session = Session::new(Server::new(Harness::new(Menu::default()).size(600, 300).incremental()));
    session.paint().unwrap();
    let (sort, delete) = (
        session.harness_mut().rect("menu-item-0").unwrap(),
        session.harness_mut().rect("menu-item-1").unwrap(),
    );
    session.set_time(1_000);
    session.pointer_moved(sort.right() - 40.0, sort.y + 14.0);
    session.paint().unwrap();
    assert_eq!(session.harness().app().open, [0]);
    session.set_time(1_010);
    session.pointer_moved(delete.right() - 8.0, delete.y + 3.0);
    session.paint().unwrap();
    assert_eq!(session.harness().app().open, [0], "on its way");
    let mut now = 1_010;
    while !session.harness().app().open.is_empty() {
        now = session
            .next_timer_ms()
            .expect("the window wakes for the end of the way")
            .max(now + 1);
        assert!(now < 2_000, "it stopped long ago");
        session.set_time(now);
        session.deliver_due_timers();
        session.paint().unwrap();
    }
    assert_eq!(now, 1_310);
    let hover = session.harness().runtime().ui().hover.clone();
    assert_eq!(hover, Some("menu-item-1".into()));
}
