//! `VirtualList::keep_rows_in_view`: what comes, goes or grows above the rows in view does not move them.
use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_ir::{LayoutStyle, Style};
use zelazo_scene::Op;
use zelazo_test::{Harness, Selector};
use zelazo_widgets::{RowHeights, virtual_list};

const ROW: f32 = 20.0;

struct Log {
    lines: Vec<u32>,
    /// The height of every line but the usual ones.
    tall: Option<(u32, f32)>,
    follows_end: bool,
    drags: bool,
}

#[derive(Clone, Debug)]
struct Lines(Vec<u32>, Option<(u32, f32)>);

impl App for Log {
    type Msg = Lines;

    fn update(&mut self, Lines(lines, tall): Lines) -> Task<Lines> {
        self.lines = lines;
        self.tall = tall;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Lines> {
        let line = |row: usize| self.lines.get(row).copied().unwrap_or_default();
        let mut list = virtual_list(cx, "log", "Log", self.lines.len(), ROW)
            .height(102.0)
            .keep_rows_in_view();
        if let Some((tall, height)) = self.tall {
            let heights = self.lines.iter().map(|line| if *line == tall { height } else { ROW });
            list = list.row_heights(&RowHeights::new(heights));
        }
        if self.follows_end {
            list = list.keep_at_end(0);
        }
        let list = list.build_keyed(line, |row| {
            Element::container(format!("line-{}", line(row)))
                .layout(LayoutStyle {
                    grow: 1.0,
                    ..LayoutStyle::default()
                })
                .style(Style {
                    fill: Some("#ff0000".into()),
                    ..Style::default()
                })
        });
        let list = if self.drags { list.drag_scrolls(None) } else { list };
        Element::container("root").child(list)
    }
}

fn open(log: Log) -> Harness<Log> {
    let mut ui = Harness::new(log).size(200, 120);
    ui.frame().expect("the first frame");
    ui
}

fn log() -> Log {
    Log {
        lines: (100..200).collect(),
        tall: None,
        follows_end: false,
        drags: false,
    }
}

/// Where a line is drawn now, on its way to its place too.
fn y(ui: &mut Harness<Log>, line: u32) -> f32 {
    let key = format!("line-{line}");
    let (list, _) = ui.display_list().expect("a display list");
    list.commands
        .iter()
        .find_map(|command| match command.op {
            Op::Fill { rect, .. } if command.key.as_str() == key => Some(rect.y),
            _ => None,
        })
        .unwrap_or_else(|| panic!("line {line} is not drawn"))
}

fn offset(ui: &Harness<Log>) -> f64 {
    ui.runtime()
        .ui()
        .scroll
        .get(&"log".into())
        .map_or(0.0, |offset| offset.y)
}

#[test]
fn lines_that_come_go_or_grow_above_leave_the_ones_in_view_where_they_are() {
    let mut ui = open(log());
    ui.scroll("log", 0.0, 410.0).unwrap();
    let there = y(&mut ui, 121);
    for (lines, tall, expected) in [
        ((97..200).collect(), None, 470.0),
        ((110..200).collect(), None, 210.0),
        ((110..260).collect(), None, 210.0),
        ((50..260).collect(), None, 1410.0),
        ((50..260).collect(), Some((60, 90.0)), 1480.0),
        (
            (50..260).filter(|line| *line != 115).collect(),
            Some((60, 90.0)),
            1460.0,
        ),
    ] {
        ui.send(Lines(lines, tall));
        assert_eq!(y(&mut ui, 121), there, "at once and not on a way there");
        assert_eq!(ui.next_animation_ms(), None);
        assert_eq!(offset(&ui), expected);
    }
    ui.send(Lines((50..260).filter(|line| *line != 120).collect(), None));
    assert_eq!(y(&mut ui, 121), there, "the first one in view went, the next stays");
    ui.assert_clean();
}

#[test]
fn a_line_that_comes_between_the_ones_in_view_still_pushes_the_rest_down() {
    let mut ui = open(log());
    ui.scroll("log", 0.0, 400.0).unwrap();
    let (first, later) = (y(&mut ui, 120), y(&mut ui, 122));
    let mut lines: Vec<u32> = (90..200).collect();
    lines.insert(31, 1);
    ui.send(Lines(lines, None));
    assert_eq!(y(&mut ui, 122), later, "it starts where it was");
    ui.clock().advance(1000);
    assert_eq!((y(&mut ui, 120), y(&mut ui, 122)), (first, later + ROW));
    ui.assert_clean();
}

#[test]
fn new_lines_show_at_the_start_and_at_an_end_that_is_followed() {
    let mut ui = open(log());
    ui.send(Lines((90..200).collect(), None));
    assert_eq!(offset(&ui), 0.0);
    let mut ui = open(Log {
        follows_end: true,
        ..log()
    });
    ui.send(Lines((90..230).collect(), None));
    y(&mut ui, 229);
    ui.scroll("log", 0.0, -200.0).unwrap();
    let there = y(&mut ui, 217);
    ui.send(Lines((100..260).collect(), None));
    assert_eq!(y(&mut ui, 217), there, "away from the end the lines in view stay");
    ui.assert_clean();
}

#[test]
fn a_glide_goes_on_from_where_the_lines_are() {
    let mut shifted = Vec::new();
    for comes in [false, true] {
        let mut ui = open(Log { drags: true, ..log() });
        ui.scroll("log", 0.0, 400.0).unwrap();
        ui.flick(Selector::Point(100.0, 90.0), Selector::Point(100.0, 20.0), 60)
            .unwrap();
        ui.clock().advance(48);
        y(&mut ui, 128);
        if comes {
            ui.send(Lines((50..200).collect(), None));
        }
        while ui.gliding() {
            ui.advance(16);
        }
        shifted.push(offset(&ui));
        ui.assert_clean();
    }
    assert!(shifted[0] > 480.0, "{shifted:?}");
    assert!((shifted[1] - shifted[0] - 1000.0).abs() < 0.001, "{shifted:?}");
}
