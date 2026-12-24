//! The snackbar widget: snacks one at a time at the bottom of the window, gone after their time unless the pointer
//! rests on them, an action the application hears, a swipe that takes one away, the page beside it still pressable.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{
    Snack, SnackEnd, SnackbarInput, SnackbarOutcome, SnackbarTime, Snackbars, button, column, snackbar,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Show(&'static str),
    Snack(SnackbarInput),
    Corner,
}

struct Page {
    snacks: Snackbars,
    ends: Vec<SnackEnd>,
    corner: usize,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Show(text) => {
                let snack = match text {
                    "Deleted" => Snack::new(text).action("Undo"),
                    "Sticky" => Snack::new(text).time(SnackbarTime::UntilDismissed),
                    _ => Snack::new(text),
                };
                self.snacks.show(snack).1.map(Msg::Snack)
            }
            Msg::Snack(input) => {
                let (outcome, task) = self.snacks.apply(input);
                self.ends.extend(outcome.map(|SnackbarOutcome { end, .. }| end));
                task.map(Msg::Snack)
            }
            Msg::Corner => {
                self.corner += 1;
                Task::none()
            }
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let corner = button(cx, "corner", "Corner")
            .on_press(Msg::Corner)
            .layout(zelazo_ir::LayoutStyle {
                position: zelazo_ir::Position::Absolute,
                inset: zelazo_ir::Edges {
                    top: None,
                    right: None,
                    bottom: Some(16.0),
                    left: Some(4.0),
                },
                ..zelazo_ir::LayoutStyle::default()
            });
        let deep = Element::container("deep")
            .layout(zelazo_ir::LayoutStyle {
                size: zelazo_ir::Size {
                    width: zelazo_ir::Dimension::Px(100.0),
                    height: zelazo_ir::Dimension::Px(40.0),
                },
                overflow_y: zelazo_ir::Overflow::Clip,
                ..zelazo_ir::LayoutStyle::default()
            })
            .with_children(snackbar(cx, &self.snacks, Msg::Snack));
        column(cx, "root", zelazo_app::Space::Md, [corner, deep]).layout(zelazo_ir::LayoutStyle {
            size: zelazo_ir::Size {
                width: zelazo_ir::Dimension::Percent(100.0),
                height: zelazo_ir::Dimension::Percent(100.0),
            },
            ..zelazo_ir::LayoutStyle::default()
        })
    }
}

fn harness() -> Harness<Page> {
    Harness::new(Page {
        snacks: Snackbars::new("snacks"),
        ends: Vec::new(),
        corner: 0,
    })
    .size(800, 300)
}

fn shown_text(ui: &mut Harness<Page>) -> Option<String> {
    ui.frame().expect("a frame");
    ui.app().snacks.shown().map(|(_, snack)| snack.text.clone())
}

#[test]
fn snacks_show_one_at_a_time_and_go_after_their_time() {
    let mut ui = harness();
    ui.send(Msg::Show("Saved"));
    ui.send(Msg::Show("Deleted"));
    let snack = ui.rect("snacks-snack").expect("the snack is drawn");
    assert!(
        snack.y + snack.height < 300.0 && snack.y > 200.0,
        "at the bottom: {snack:?}"
    );
    assert!(
        (snack.x + snack.width / 2.0 - 400.0).abs() < 1.0,
        "in the middle: {snack:?}"
    );
    ui.advance(3999);
    assert_eq!(shown_text(&mut ui).as_deref(), Some("Saved"));
    ui.advance(1);
    assert_eq!(
        shown_text(&mut ui).as_deref(),
        Some("Deleted"),
        "the next one after 4 s"
    );
    ui.click("snacks-action").expect("its action");
    assert_eq!(ui.app().ends, [SnackEnd::TimedOut, SnackEnd::Action]);
    assert_eq!(shown_text(&mut ui), None);
    ui.rect("snacks-snack").unwrap_err();
    ui.advance(10_000);
    assert_eq!(ui.app().ends.len(), 2, "no timer is left behind");
}

#[test]
fn the_pointer_resting_on_a_snack_keeps_it_and_the_page_beside_it_stays_pressable() {
    let mut ui = harness();
    ui.send(Msg::Show("Saved"));
    ui.advance(1000);
    ui.hover("snacks-text").unwrap();
    ui.advance(20_000);
    assert_eq!(
        shown_text(&mut ui).as_deref(),
        Some("Saved"),
        "kept while the pointer is on it"
    );
    ui.click("corner").expect("the button beside the snack row");
    assert_eq!(ui.app().corner, 1);
    ui.advance(2999);
    assert_eq!(shown_text(&mut ui).as_deref(), Some("Saved"));
    ui.advance(1);
    assert_eq!(shown_text(&mut ui), None, "3 s left when the pointer went");
}

#[test]
fn a_sideways_swipe_takes_the_snack_away_and_a_short_one_does_not() {
    let mut ui = harness();
    ui.send(Msg::Show("Saved"));
    ui.send(Msg::Show("Sticky"));
    let snack = ui.rect("snacks-snack").unwrap();
    let (y, middle) = (snack.y + snack.height / 2.0, snack.x + snack.width / 2.0);
    ui.drag(Selector::Point(middle, y), Selector::Point(middle + 20.0, y))
        .unwrap();
    assert_eq!(
        shown_text(&mut ui).as_deref(),
        Some("Saved"),
        "a short drag puts it back"
    );
    ui.drag(
        Selector::Point(middle, y),
        Selector::Point(middle + snack.width / 2.0, y),
    )
    .unwrap();
    assert_eq!(ui.app().ends, [SnackEnd::Swiped]);
    assert_eq!(shown_text(&mut ui).as_deref(), Some("Sticky"));
    ui.advance(60_000);
    assert_eq!(shown_text(&mut ui).as_deref(), Some("Sticky"), "until dismissed");
    assert!(ui.failures().unwrap().is_empty());
}

#[test]
fn the_next_snack_shown_under_the_pointer_waits_for_it_to_leave() {
    let mut ui = harness();
    ui.send(Msg::Show("Deleted"));
    ui.send(Msg::Show("Saved"));
    ui.click("snacks-action").unwrap();
    assert_eq!(shown_text(&mut ui).as_deref(), Some("Saved"));
    ui.advance(10_000);
    assert_eq!(
        shown_text(&mut ui).as_deref(),
        Some("Saved"),
        "the pointer is still on it"
    );
    ui.hover("corner").unwrap();
    ui.advance(4000);
    assert_eq!(shown_text(&mut ui), None);
    assert_eq!(ui.app().ends, [SnackEnd::Action, SnackEnd::TimedOut]);
}

#[test]
fn a_swipe_the_system_takes_away_puts_the_snack_back() {
    let mut ui = harness();
    ui.send(Msg::Show("Saved"));
    let middle = ui.rect("snacks-snack").unwrap().center();
    let style = |ui: &Harness<Page>| {
        ui.runtime()
            .node()
            .find(&"snacks-snack".into())
            .map(|node| node.style.clone())
    };
    ui.hover(Selector::Point(middle.x, middle.y)).unwrap();
    let rest = style(&ui);
    ui.press_down(Selector::Point(middle.x, middle.y)).unwrap();
    ui.drag_to(middle.x + 20.0, middle.y).unwrap();
    assert_ne!(style(&ui), rest, "it follows the pointer");
    ui.cancel_press();
    ui.frame().unwrap();
    assert_eq!(style(&ui), rest);
    ui.advance(4000);
    assert_eq!(ui.app().ends, [SnackEnd::TimedOut]);
}
