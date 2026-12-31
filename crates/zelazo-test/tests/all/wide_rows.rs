//! A list whose rows are wider than it is: lines that do not wrap.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Style, TextOverflow};
use zelazo_test::Harness;
use zelazo_widgets::{ListInput, ListState, label, virtual_list};

const WIDTH: f32 = 900.0;

#[derive(Default)]
struct Log {
    list: ListState,
    narrow: bool,
}

impl App for Log {
    type Msg = ListInput;

    fn update(&mut self, msg: ListInput) -> Task<ListInput> {
        self.list.apply(msg);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ListInput> {
        let width = if self.narrow { 100.0 } else { WIDTH };
        virtual_list(cx, "log", "Log", 1000, 20.0)
            .row_width(width)
            .rubber_band()
            .build_many(
                &self.list,
                |at| {
                    label(&format!("line-{at}"), format!("Line {at}"))
                        .style(Style::default().text_overflow(TextOverflow::Visible))
                },
                |input| input,
            )
    }
}

fn row(h: &mut Harness<Log>, key: &str) -> (f32, f32) {
    let tree = h.tree().expect("a tree");
    let rect = tree.node(key).expect("the row").rect;
    (rect.x, rect.width)
}

#[test]
fn rows_wider_than_the_list_scroll_sideways_and_narrower_ones_fill_it() {
    let mut h = Harness::new(Log::default()).size(300, 200);
    assert_eq!(row(&mut h, "log-row-3").1, WIDTH);
    h.scroll("log", 5000.0, 0.0).unwrap();
    assert_eq!(row(&mut h, "log-row-3").0, 299.0 - WIDTH, "to the end and no further");
    h.scroll("log", 0.0, 4000.0).unwrap();
    assert_eq!(
        row(&mut h, "log-row-202").0,
        299.0 - WIDTH,
        "down keeps the place across"
    );
    h.assert_clean();

    let mut h = Harness::new(Log {
        narrow: true,
        ..Log::default()
    })
    .size(300, 200);
    assert_eq!(row(&mut h, "log-row-3").1, 298.0);
    h.scroll("log", 50.0, 0.0).unwrap();
    assert_eq!(row(&mut h, "log-row-3").0, 1.0);
}

#[test]
fn the_arrows_across_scroll_it_and_a_row_chosen_with_the_keys_keeps_the_place() {
    let mut h = Harness::new(Log::default()).size(300, 200);
    h.click((50.0, 30.0)).unwrap();
    h.key(Key::Right).unwrap();
    h.settle();
    let after = row(&mut h, "log-row-1").0;
    assert!(after < 1.0, "Right scrolls: {after}");
    h.key(Key::Down).unwrap();
    assert_eq!(row(&mut h, "log-row-2").0, after);
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [2]);
    h.key(Key::Left).unwrap();
    h.settle();
    assert_eq!(row(&mut h, "log-row-1").0, 1.0);
}

#[test]
fn a_rubber_band_stands_under_the_pointer_in_a_list_scrolled_sideways() {
    let mut h = Harness::new(Log::default()).size(300, 200);
    h.scroll("log", 200.0, 0.0).unwrap();
    h.press_at((100.0, 45.0), Modifiers::NONE, 1).unwrap();
    h.drag_to(180.0, 110.0).unwrap();
    let tree = h.tree().unwrap();
    let band = tree.node("log-band").expect("a band").rect;
    assert_eq!((band.x, band.width), (100.0, 80.0));
    assert_eq!(h.app().list.chosen.rows().collect::<Vec<_>>(), [2, 3, 4, 5]);
}
