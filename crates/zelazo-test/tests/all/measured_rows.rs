//! `VirtualList::measure_rows`: rows as high as their wrapped text, of which only the ones in sight are measured.
use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_layout::Rect;
use zelazo_test::Harness;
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
