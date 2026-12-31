//! `VirtualList::measure_rows`: rows as high as their wrapped text, of which only the ones in sight are measured.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_layout::Rect;
use zelazo_scene::Op;
use zelazo_test::{DesignRules, Harness};
use zelazo_theme::TextScale;
use zelazo_widgets::{ListInput, ListState, virtual_list};

const GUESS: f32 = 20.0;
const LIST: &str = "chat";

#[derive(Clone)]
struct Chat {
    room: &'static str,
    messages: Vec<u32>,
    follows_end: bool,
    go_to: Option<(u64, usize)>,
    selection: Option<ListState>,
}

#[derive(Clone, Debug)]
enum Msg {
    Said(Vec<u32>),
    Room(&'static str, Vec<u32>),
    GoTo(u64, usize),
    List(ListInput),
}

/// One to twelve times the same words, so the heights differ and many rows are much higher than the guess.
fn text(message: u32) -> String {
    format!(
        "{message}: {}",
        "words that wrap somewhere ".repeat((message % 12) as usize + 1)
    )
}

impl App for Chat {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Said(messages) => self.messages = messages,
            Msg::Room(room, messages) => {
                self.room = room;
                self.messages = messages;
            }
            Msg::GoTo(request, row) => self.go_to = Some((request, row)),
            Msg::List(input) => {
                if let Some(state) = &mut self.selection {
                    state.apply(input);
                }
            }
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        cx.scroll_place(LIST, self.room);
        let id = |row: usize| self.messages.get(row).copied().unwrap_or_default();
        let mut list = virtual_list(cx, LIST, "Chat", self.messages.len(), GUESS).measure_rows();
        if self.follows_end {
            list = list.keep_at_end(0);
        }
        if let Some((request, row)) = self.go_to {
            list = list.scroll_to_row(request, row);
        }
        let row = |row| Element::text(format!("text-{}", id(row)), text(id(row)));
        let list = match &self.selection {
            Some(state) => list.build_keyed_many(state, id, row, Msg::List),
            None => list.build_keyed(id, row),
        };
        Element::container("root").child(list)
    }
}

fn chat(messages: std::ops::Range<u32>) -> Chat {
    Chat {
        room: "one",
        messages: messages.collect(),
        follows_end: false,
        go_to: None,
        selection: None,
    }
}

fn open(chat: Chat) -> Harness<Chat> {
    let mut ui = Harness::new(chat).size(300, 400);
    ui.frame().expect("the first frame");
    ui
}

fn rect(ui: &mut Harness<Chat>, key: &str) -> Option<Rect> {
    ui.rect(key).ok()
}

fn y(ui: &mut Harness<Chat>, message: u32) -> f32 {
    rect(ui, &format!("chat-row-{message}"))
        .unwrap_or_else(|| panic!("message {message} is not built"))
        .y
}

fn first_in_view(ui: &mut Harness<Chat>) -> u32 {
    let messages = ui.app().messages.clone();
    let starts_in_view = |message: &u32| rect(ui, &format!("chat-row-{message}")).is_some_and(|row| row.y >= 0.0);
    messages.into_iter().find(starts_in_view).expect("a row in view")
}

/// The rows of the messages stand one under another, each as high as its text, and fill the list.
fn check_rows(ui: &mut Harness<Chat>) {
    let messages = ui.app().messages.clone();
    let mut end: Option<f32> = None;
    for message in messages {
        let Some(row) = rect(ui, &format!("chat-row-{message}")) else {
            continue;
        };
        let text = rect(ui, &format!("text-{message}")).expect("a row has its text");
        assert!(
            row.height >= text.height && row.height < text.height + 1.0,
            "{message}: {row:?} {text:?}"
        );
        if let Some(end) = end {
            assert!(
                (row.y - end).abs() < 0.01,
                "{message} starts at {} and not {end}",
                row.y
            );
        }
        end = Some(row.y + row.height);
    }
    assert!(end.is_some_and(|end| end >= 399.0), "the rows end at {end:?}");
    ui.assert_clean();
}

#[test]
fn each_row_is_as_high_as_its_wrapped_text() {
    let mut ui = open(chat(0..2000));
    check_rows(&mut ui);
    assert!(rect(&mut ui, "chat-row-40").is_none(), "only what is in sight is built");
}

#[test]
fn scrolling_over_rows_not_seen_yet_moves_the_ones_in_view_only_as_far_as_the_wheel() {
    let mut ui = open(Chat {
        follows_end: true,
        ..chat(0..500)
    });
    check_rows(&mut ui);
    let last = rect(&mut ui, "chat-row-499").expect("the end is in sight");
    assert!((last.y + last.height - 399.0).abs() < 0.01, "{last:?}");
    for _ in 0..60 {
        let first = first_in_view(&mut ui);
        let before = y(&mut ui, first);
        ui.scroll(LIST, 0.0, -70.0).unwrap();
        assert!((y(&mut ui, first) - before - 70.0).abs() < 0.01, "message {first}");
        check_rows(&mut ui);
    }
}

#[test]
fn older_messages_above_and_a_narrower_window_leave_the_first_row_in_view() {
    let mut ui = open(chat(1000..1500));
    ui.scroll(LIST, 0.0, 900.0).unwrap();
    let first = first_in_view(&mut ui);
    let there = y(&mut ui, first);
    ui.send(Msg::Said((700..1500).collect()));
    assert!((y(&mut ui, first) - there).abs() < 0.01);
    check_rows(&mut ui);
    ui.resize(200, 400);
    assert!((y(&mut ui, first) - there).abs() < 0.01);
    check_rows(&mut ui);
}

#[test]
fn a_far_row_asked_for_is_shown_whole() {
    let mut ui = open(chat(0..3000));
    for (request, row) in [(1, 2000), (2, 2999), (3, 11), (4, 1500)] {
        ui.send(Msg::GoTo(request, row));
        let place = rect(&mut ui, &format!("chat-row-{row}")).expect("the row is built");
        assert!(place.y >= 0.0 && place.y + place.height <= 400.0, "{row}: {place:?}");
        check_rows(&mut ui);
    }
}

#[test]
fn each_conversation_comes_back_to_its_row() {
    let mut ui = open(chat(0..500));
    ui.scroll(LIST, 0.0, 3000.0).unwrap();
    let first = first_in_view(&mut ui);
    let there = y(&mut ui, first);
    ui.send(Msg::Room("two", (5000..5005).collect()));
    ui.frame().unwrap();
    ui.send(Msg::Room("one", (0..500).collect()));
    assert!((y(&mut ui, first) - there).abs() < 0.01);
    check_rows(&mut ui);
}

#[test]
fn rows_may_have_names_that_no_key_may_hold() {
    struct Channels;
    impl App for Channels {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, cx: &ViewCx) -> Element<()> {
            let names = ["#linux", "##linux", "zażółć gęślą", "plain"];
            let list = virtual_list(cx, "channels", "Channels", names.len(), GUESS).build_keyed(
                |row| names.get(row).copied().unwrap_or_default(),
                |row| Element::text(format!("name-{row}"), names.get(row).copied().unwrap_or_default()),
            );
            Element::container("root").child(list)
        }
    }
    let mut ui = Harness::new(Channels).size(300, 200);
    ui.assert_clean();
    ui.rect("channels-row-plain")
        .expect("a name that is a key stays as it is");
}

#[test]
fn the_cursor_walks_over_rows_of_any_height() {
    let mut ui = open(Chat {
        selection: Some(ListState::default()),
        ..chat(0..300)
    });
    ui.click("chat-row-1").unwrap();
    for row in 2..40 {
        ui.press_key(Key::Down, Modifiers::default()).unwrap();
        let place = rect(&mut ui, &format!("chat-row-{row}")).expect("the row is built");
        assert!(place.y >= 0.0 && place.y + place.height <= 400.0, "{row}: {place:?}");
    }
    check_rows(&mut ui);
}

#[test]
fn a_larger_text_makes_the_rows_higher() {
    for follows_end in [false, true] {
        let mut ui = open(Chat {
            follows_end,
            ..chat(0..300)
        });
        assert_eq!(
            ui.unfit(&DesignRules::desktop()).unwrap(),
            [],
            "at the end: {follows_end}"
        );
        ui.set_text_scale(TextScale::new(1.5).unwrap());
        check_rows(&mut ui);
    }
}

/// The rows that come back from a case are the ones that were there, and none of them appears anew.
#[test]
fn the_rows_are_there_whole_after_the_other_sizes_were_tried() {
    for follows_end in [false, true] {
        let mut ui = open(Chat {
            follows_end,
            ..chat(0..300)
        });
        let before = ui.png().unwrap();
        ui.unfit(&DesignRules::desktop()).unwrap();
        assert!(ui.png().unwrap() == before, "at the end: {follows_end}");
        assert_eq!(ui.next_animation_ms(), None, "at the end: {follows_end}");
    }
}

/// A row on its way to its place starts from where it was seen.
#[test]
fn rows_that_grow_at_the_end_of_the_list_glide_from_where_they_were() {
    let mut ui = open(Chat {
        follows_end: true,
        ..chat(0..300)
    });
    ui.send(Msg::Said((0..300).collect()));
    let before = y(&mut ui, 299);
    ui.set_text_scale(TextScale::new(1.5).unwrap());
    let after = y(&mut ui, 299);
    let (list, _) = ui.display_list().expect("a display list");
    let drawn = list.commands.iter().find_map(|command| match command.op {
        Op::Text { rect, .. } if command.key.as_str() == "text-299" => Some(rect.y),
        _ => None,
    });
    assert!(after < before, "the text is higher now: {before} {after}");
    assert!(
        drawn.is_some_and(|y| (after - 1.0..=before + 1.0).contains(&y)),
        "from {before} to {after} by way of {drawn:?}"
    );
}

/// They have no motion while they are measured, and had to fade in with the next build of the view.
#[test]
fn the_rows_stay_in_sight_with_the_first_press_and_after_a_resize() {
    let mut ui = open(Chat {
        selection: Some(ListState::default()),
        ..chat(0..300)
    });
    let faded = |ui: &mut Harness<Chat>| {
        let (list, _) = ui.display_list().expect("a display list");
        let texts = list.commands.iter().filter_map(|command| match command.op {
            Op::Text { color, .. } => Some(color.a),
            _ => None,
        });
        texts.filter(|&alpha| alpha < 200).count()
    };
    assert_eq!(faded(&mut ui), 0);
    ui.click("chat-row-1").unwrap();
    assert_eq!(faded(&mut ui), 0);
    ui.resize(260, 400);
    assert_eq!(faded(&mut ui), 0);
    ui.click("chat-row-2").unwrap();
    assert_eq!(faded(&mut ui), 0);
}

struct Low {
    from_end: bool,
}

const FAR_TOO_HIGH: f32 = 1000.0;
const LOW_ROWS: usize = 100_000;

impl App for Low {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let mut list = virtual_list(cx, LIST, "Low", LOW_ROWS, FAR_TOO_HIGH)
            .measure_rows()
            .overscan(0);
        if self.from_end {
            list = list.keep_at_end(0);
        }
        Element::container("root").child(list.build(|row| Element::text(format!("low-{row}"), row.to_string())))
    }
}

#[test]
fn rows_much_lower_than_the_guess_fill_the_list_all_the_same() {
    for from_end in [false, true] {
        let mut ui = Harness::new(Low { from_end }).size(300, 2000);
        ui.frame().unwrap();
        let mut y = |row: usize| {
            let rect = ui.rect(format!("{LIST}-row-{row}"));
            rect.unwrap_or_else(|_| panic!("no row {row}, from the end: {from_end}"))
        };
        let (nearest, step) = if from_end { (LOW_ROWS - 1, -1) } else { (0, 1) };
        let height = y(nearest).height;
        let across = (1990.0 / height) as usize;
        assert!(across > 50);
        let furthest = nearest.checked_add_signed(step * across as isize).unwrap();
        assert_eq!((y(furthest).y - y(nearest).y).abs(), across as f32 * height);
    }
}
