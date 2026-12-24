//! The difference of two tree dumps reads like what a person would say changed on the screen.
use zelazo_app::{App, Element, Space, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Size};
use zelazo_test::{Harness, TreeChange};
use zelazo_widgets::{button, column, label};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Banner,
    Rename,
    Lock,
    Drop,
}

#[derive(Default)]
struct Page {
    banner: bool,
    renamed: bool,
    locked: bool,
    dropped: bool,
}

impl App for Page {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Banner => self.banner = true,
            Msg::Rename => self.renamed = true,
            Msg::Lock => self.locked = true,
            Msg::Drop => self.dropped = true,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let mut rows = Vec::new();
        if self.banner {
            rows.push(label("banner", "Saved").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(30.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            }));
        }
        rows.push(label("title", if self.renamed { "Patients (3)" } else { "Patients" }));
        rows.push(column(
            cx,
            "actions",
            Space::Sm,
            [
                button(cx, "save", "Save").disabled(self.locked).on_press(Msg::Rename),
                button(cx, "more", "More").on_press(Msg::Lock),
            ],
        ));
        if !self.dropped {
            rows.push(button(cx, "delete", "Delete").on_press(Msg::Drop));
        }
        column(cx, "root", Space::Md, rows)
    }
}

#[test]
fn a_diff_names_what_appeared_moved_changed_and_went() {
    let mut ui = Harness::new(Page::default()).size(320, 320);
    let start = ui.tree().unwrap();
    assert!(start.diff(&start).is_empty());
    assert_eq!(start.diff(&start).to_string(), "no differences");

    ui.send(Msg::Rename);
    let renamed = ui.tree().unwrap();
    assert_eq!(
        start.diff(&renamed).lines(),
        ["label \"Patients (3)\" (title): text \"Patients\" -> \"Patients (3)\""]
    );

    ui.send(Msg::Banner);
    let with_banner = ui.tree().unwrap();
    assert_eq!(
        renamed.diff(&with_banner).lines(),
        [
            "label \"Saved\" (banner) appeared",
            "3 nodes in group (root) moved 42 px down (with 5 nodes inside)"
        ],
        "what stands under the banner went down as one"
    );

    ui.send(Msg::Lock);
    ui.send(Msg::Drop);
    let end = ui.tree().unwrap();
    let diff = with_banner.diff(&end);
    let lines = diff.lines();
    assert!(
        lines.contains(&"button \"Delete\" (delete) disappeared".to_owned()),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("button \"Save\" (save): state ") && line.contains("disabled")),
        "{lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.contains("(save")).count(),
        1,
        "the label of a disabled button changes its color with it, which is not said again: {lines:?}"
    );
    assert!(diff.changes.iter().any(|change| matches!(
        change,
        TreeChange::Removed { path, .. } if path == "root/delete"
    )));
    let json = serde_json::to_string(&diff).unwrap();
    assert_eq!(serde_json::from_str::<zelazo_test::TreeDiff>(&json).unwrap(), diff);
}

struct Rows(u8);

impl App for Rows {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 += 1;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let rows = (0..6).map(|index| label(&format!("row_{index}"), format!("Row {index}")));
        let mut shown = Vec::new();
        if self.0 > 0 {
            shown.push(label("notice", "New").layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(100.0),
                    height: Dimension::Px(13.0),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            }));
        }
        shown.extend(rows);
        column(cx, "list", Space::Md, shown)
    }
}

#[test]
fn rows_that_moved_together_are_one_sentence() {
    let mut ui = Harness::new(Rows(0)).size(320, 320);
    let before = ui.tree().unwrap();
    ui.send(());
    let lines = before.diff(&ui.tree().unwrap()).lines();
    assert_eq!(
        lines,
        [
            "label \"New\" (notice) appeared",
            "6 nodes in group (list) moved 25 px down"
        ]
    );
}

struct Pages(bool);

impl App for Pages {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        self.0 = !self.0;
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let page = if self.0 { "b" } else { "a" };
        let rows = (0..7).map(|index| label(&format!("{page}_{index}"), format!("{page} {index}")));
        column(cx, "page", Space::Md, rows)
    }
}

#[test]
fn a_page_that_was_swapped_is_two_sentences() {
    let mut ui = Harness::new(Pages(false)).size(320, 320);
    let before = ui.tree().unwrap();
    ui.send(());
    let lines = before.diff(&ui.tree().unwrap()).lines();
    assert_eq!(
        lines,
        [
            "7 nodes in group (page) (label \"a 0\" (a_0), label \"a 1\" (a_1), label \"a 2\" (a_2) and 4 more) disappeared",
            "7 nodes in group (page) (label \"b 0\" (b_0), label \"b 1\" (b_1), label \"b 2\" (b_2) and 4 more) appeared"
        ]
    );
}

struct Stretched;

impl App for Stretched {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let rows = (0..5).map(|row| {
            column(
                cx,
                &format!("row-{row}"),
                Space::Sm,
                [label(&format!("text-{row}"), "x")],
            )
        });
        column(cx, "rows", Space::Sm, rows)
    }
}

#[test]
fn rows_that_all_grew_with_their_box_are_said_once() {
    let mut h = Harness::new(Stretched).size(300, 300);
    let before = h.tree().unwrap();
    h.resize(334, 300);
    let lines = before.diff(&h.tree().unwrap()).lines();
    let rows: Vec<_> = lines.iter().filter(|line| line.contains("in group (rows)")).collect();
    assert_eq!(rows, ["5 nodes in group (rows) became 34 px wider"], "{lines:#?}");
    assert!(!lines.iter().any(|line| line.contains("(row-3)")), "{lines:#?}");
}
