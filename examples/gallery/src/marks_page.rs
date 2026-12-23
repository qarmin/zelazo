//! Small pieces around the controls: a segmented choice, badges and counts, keys of shortcuts, a breadcrumb.

use zelazo_app::{Element, KeyChord, Modifiers, Space, ViewCx};
use zelazo_widgets::{
    BadgeKind, badge, breadcrumb, button, group_box, key_caps, label, muted, row_wrap, segmented, with_count,
};

use crate::{Gallery, Msg};

const VIEWS: [&str; 3] = ["List", "Grid", "Columns"];
const PATH: [&str; 4] = ["Home", "Projects", "zelazo", "docs"];
const KINDS: [(&str, BadgeKind); 6] = [
    ("draft", BadgeKind::Neutral),
    ("new", BadgeKind::Accent),
    ("passed", BadgeKind::Success),
    ("slow", BadgeKind::Warning),
    ("failed", BadgeKind::Danger),
    ("beta", BadgeKind::Info),
];
/// What one press adds, so the count soon passes the most it shows.
const ARRIVED: u32 = 37;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkMsg {
    View(usize),
    /// Up to this part of the path.
    Up(usize),
    Arrived,
    Read,
}

/// What the page keeps: the chosen view, how deep in the path the user is, and the messages not read yet.
#[derive(Clone, Copy, Debug)]
pub struct Marks {
    pub view: usize,
    pub depth: usize,
    pub unread: u32,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            view: 0,
            depth: PATH.len() - 1,
            unread: 3,
        }
    }
}

impl Marks {
    pub fn update(&mut self, msg: MarkMsg) {
        match msg {
            MarkMsg::View(view) => self.view = view,
            MarkMsg::Up(depth) => self.depth = depth,
            MarkMsg::Arrived => self.unread += ARRIVED,
            MarkMsg::Read => self.unread = 0,
        }
    }
}

impl Gallery {
    pub(crate) fn marks_page(&self, cx: &ViewCx) -> Vec<Element<Msg>> {
        let marks = &self.marks;
        let view = VIEWS.get(marks.view).copied().unwrap_or_default();
        let views = group_box(
            cx,
            "segments",
            "Segmented",
            [row_wrap(
                cx,
                "segments-row",
                Space::Lg,
                [
                    segmented(cx, "view", "View", VIEWS, marks.view).on_select(|view| Msg::Mark(MarkMsg::View(view))),
                    segmented(cx, "view-off", "View, disabled", VIEWS, 1)
                        .disabled(true)
                        .on_select(|_| Msg::Shown),
                    muted("view-chosen", format!("{view} view")),
                ],
            )],
        );
        let path = group_box(
            cx,
            "path-box",
            "Breadcrumb",
            [breadcrumb(
                cx,
                "path",
                "Folder",
                PATH.iter().take(marks.depth + 1).copied(),
                |depth| Msg::Mark(MarkMsg::Up(depth)),
            )],
        );
        let kinds = KINDS.map(|(word, kind)| badge(cx, &format!("badge-{word}"), word, kind));
        let badges = group_box(cx, "badges", "Badges", [row_wrap(cx, "badges-row", Space::Sm, kinds)]);
        let inbox = button(cx, "inbox", "Mark all read")
            .secondary()
            .on_press(Msg::Mark(MarkMsg::Read));
        let counts = group_box(
            cx,
            "counts",
            "A count on a button",
            [row_wrap(
                cx,
                "counts-row",
                Space::Lg,
                [
                    with_count(cx, "unread", inbox, marks.unread, format!("{} unread", marks.unread)),
                    button(cx, "arrive", "More messages").on_press(Msg::Mark(MarkMsg::Arrived)),
                ],
            )],
        );
        vec![views, path, badges, counts, shortcuts(cx)]
    }
}

fn shortcuts(cx: &ViewCx) -> Element<Msg> {
    use zelazo_app::Key;

    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };
    let rows = [
        ("find", "Find", KeyChord::new(Key::Char('f'), Modifiers::CTRL)),
        ("window", "New window", KeyChord::new(Key::Char('n'), ctrl_shift)),
        ("zoom", "Zoom in", KeyChord::new(Key::Char('+'), Modifiers::CTRL)),
        ("page", "Next tab", KeyChord::new(Key::PageDown, Modifiers::CTRL)),
        ("reload", "Reload", KeyChord::new(Key::F(5), Modifiers::NONE)),
    ];
    let keys = rows.into_iter().flat_map(|(key, what, chord)| {
        [
            label(&format!("keys-{key}-label"), what),
            key_caps(cx, &format!("keys-{key}"), chord),
        ]
    });
    group_box(cx, "keys", "Shortcuts", [row_wrap(cx, "keys-row", Space::Md, keys)])
}
