use std::ops::Range;

use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_widgets::{column, label, virtual_list};

#[derive(Clone, Debug)]
enum Msg {
    Visible(Range<usize>),
    Toggle,
}

#[derive(Default)]
struct Thumbnails {
    told: Vec<Range<usize>>,
    hidden: bool,
}

impl App for Thumbnails {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Visible(rows) => self.told.push(rows),
            Msg::Toggle => self.hidden = !self.hidden,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        if self.hidden {
            return Element::container("empty");
        }
        let list = virtual_list(cx, "files", "Files", 1000, 20.0)
            .build(|i| label(&format!("name{i}"), format!("File {i}")))
            .on_visible(Msg::Visible);
        column(cx, "page", Space::Md, [list])
    }
}

#[test]
fn the_application_hears_the_rows_in_view_when_scrolled_and_resized_but_not_when_nothing_changed() {
    let mut h = Harness::new(Thumbnails::default()).size(300, 240);
    h.tree().unwrap();
    let first = h.app().told.clone();
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].start, 0);
    assert!((8..13).contains(&first[0].end), "{first:?}");

    h.tree().unwrap();
    assert_eq!(h.app().told, first);

    h.scroll("files", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    let scrolled = h.app().told.last().cloned().unwrap();
    assert_eq!(scrolled.start, 100);

    h.resize(300, 440);
    h.tree().unwrap();
    let taller = h.app().told.last().cloned().unwrap();
    assert_eq!(taller.start, 100);
    assert!(taller.end > scrolled.end + 5, "{scrolled:?} {taller:?}");
}

#[test]
fn a_list_that_comes_back_is_told_its_rows_again() {
    let mut h = Harness::new(Thumbnails::default()).size(300, 240);
    h.tree().unwrap();
    let before = h.app().told.len();
    h.runtime_mut().send(Msg::Toggle);
    h.tree().unwrap();
    h.runtime_mut().send(Msg::Toggle);
    h.tree().unwrap();
    assert_eq!(h.app().told.len(), before + 1, "{:?}", h.app().told);
}

struct Sheet {
    columns: Vec<zelazo_widgets::TableColumn>,
    told: Vec<Range<usize>>,
}

impl App for Sheet {
    type Msg = Result<Range<usize>, zelazo_widgets::TableInput>;

    fn update(&mut self, msg: Self::Msg) -> Task<Self::Msg> {
        if let Ok(rows) = msg {
            self.told.push(rows);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Self::Msg> {
        zelazo_widgets::table(cx, "sheet", "Sheet", &self.columns, 1000, 200.0)
            .build(|row, column| format!("{row}:{column}"), Err)
            .on_visible(Ok)
    }
}

#[test]
fn a_table_tells_the_rows_in_view_too() {
    let columns = vec![zelazo_widgets::TableColumn::new("a", "A", 100.0)];
    let mut h = Harness::new(Sheet {
        columns,
        told: Vec::new(),
    })
    .size(300, 300);
    h.tree().unwrap();
    assert_eq!(h.app().told.len(), 1, "{:?}", h.app().told);
    assert_eq!(h.app().told[0].start, 0);
    h.scroll("sheet-body", 0.0, 26.0 * 100.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().told.last().map(|rows| rows.start), Some(100));
}

#[derive(Default)]
struct Folders {
    told: Vec<Range<usize>>,
}

impl App for Folders {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if let Msg::Visible(rows) = msg {
            self.told.push(rows);
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let rows: Vec<zelazo_widgets::TreeRow> = (0..500)
            .map(|i| zelazo_widgets::TreeRow {
                id: i.to_string(),
                label: format!("Folder {i}"),
                depth: 0,
                has_children: false,
                expanded: false,
            })
            .collect();
        let tree = zelazo_widgets::tree_view(cx, "tree", "Tree", &rows)
            .height(200.0)
            .build(|_| Msg::Toggle)
            .on_visible(Msg::Visible);
        column(cx, "page", Space::Md, [tree])
    }
}

#[test]
fn a_tree_tells_the_rows_in_view_after_a_scroll() {
    let mut h = Harness::new(Folders::default()).size(300, 300);
    h.tree().unwrap();
    let first = h.app().told.last().cloned().unwrap();
    assert_eq!(first.start, 0);
    h.scroll("tree", 0.0, 2400.0).unwrap();
    h.tree().unwrap();
    assert_eq!(h.app().told.last().unwrap().start, 100);
}

struct Source {
    editor: zelazo_text_core::Editor,
    told: Vec<Range<usize>>,
}

#[derive(Clone, Debug)]
enum SourceMsg {
    Input(zelazo_widgets::EditorInput),
    Visible(Range<usize>),
}

impl App for Source {
    type Msg = SourceMsg;

    fn update(&mut self, msg: SourceMsg) -> Task<SourceMsg> {
        match msg {
            SourceMsg::Input(input) => {
                zelazo_widgets::apply_input(&mut self.editor, input);
            }
            SourceMsg::Visible(lines) => self.told.push(lines),
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<SourceMsg> {
        zelazo_widgets::code_editor(cx, "ed", "Code", &self.editor)
            .height(200.0)
            .build(SourceMsg::Input)
            .on_visible(SourceMsg::Visible)
    }
}

#[test]
fn a_code_editor_tells_the_lines_in_view_after_a_scroll() {
    let text = (0..500).map(|i| format!("line {i}\n")).collect::<Vec<_>>().concat();
    let mut h = Harness::new(Source {
        editor: zelazo_text_core::Editor::new(&text),
        told: Vec::new(),
    })
    .size(400, 300);
    h.tree().unwrap();
    assert_eq!(h.app().told.last().map(|lines| lines.start), Some(0));
    h.scroll("ed", 0.0, 2000.0).unwrap();
    h.tree().unwrap();
    let start = h.app().told.last().map(|lines| lines.start).unwrap();
    assert!(start > 50, "{start}");
}
