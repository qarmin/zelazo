//! Small pieces around the controls: a segmented choice, badges and counts, keys of shortcuts, a breadcrumb, the
//! steps of a process, boxes that stand for content still loading, and a list the user orders.

use zelazo_app::{Element, KeyChord, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Dimension;
use zelazo_widgets::{
    BadgeKind, ButtonKind, ChordInput, ChordState, MenuButtonInput, MenuButtonState, MenuItem, ReorderInput,
    ReorderRow, ReorderState, avatar, badge, banner, breadcrumb, button, chord_field, column, group_box, key_caps,
    label, menu_button, muted, pagination, reorder_list, row, row_wrap, segmented, skeleton, status_page, stepper,
    with_count, with_rich_tooltip,
};

use crate::{
    Gallery, Msg,
    baskets::{BasketMsg, Baskets},
    contacts::Contacts,
    feed::{Feed, FeedMsg},
    palette::MARK_READ,
    playlist::{Playlist, PlaylistMsg},
    queue::{Queue, QueueMsg},
};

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
const STEPS: [&str; 4] = ["File", "Columns", "Preview", "Import"];
const EXPORTS: [&str; 3] = ["PNG", "PDF", "SVG"];
const PEOPLE: [&str; 6] = [
    "Ada Lovelace",
    "Alan Turing",
    "Barbara Liskov",
    "Edsger Dijkstra",
    "Grace Hopper",
    "Łukasz Żak",
];
const LARGE_AVATAR: f32 = 64.0;
const LIST_AVATAR: f32 = 32.0;
const LAYERS: [&str; 5] = ["Labels", "Roads", "Rivers", "Forests", "Terrain"];
/// Pages of a search, more than fit in a row.
const FOUND: usize = 24;
const LAYER_HEIGHT: f32 = 32.0;

#[derive(Clone, Debug, PartialEq)]
pub enum MarkMsg {
    View(usize),
    /// Up to this part of the path.
    Up(usize),
    Arrived,
    Read,
    /// To this step of the import.
    Step(usize),
    Layers(ReorderInput),
    Chord(ChordInput),
    /// The menu of the button that only opens one.
    New(MenuButtonInput),
    /// The menu beside the action of the split button.
    Export(MenuButtonInput),
    ExportAgain,
    /// To this page of what a search found.
    Found(usize),
    /// The banner did what it offered.
    Online(bool),
    Feed(FeedMsg),
    Baskets(BasketMsg),
    Queue(QueueMsg),
    Playlist(PlaylistMsg),
}

/// What the page keeps: the chosen view, how deep in the path the user is, the messages not read yet, and the layers
/// of a map in the order the user gave them.
#[derive(Clone, Debug)]
pub struct Marks {
    pub view: usize,
    pub depth: usize,
    pub unread: u32,
    pub step: usize,
    pub layers: [&'static str; LAYERS.len()],
    pub layer_order: ReorderState,
    pub chord: ChordState,
    pub new_menu: MenuButtonState,
    pub export_menu: MenuButtonState,
    /// The format the split button exports in.
    pub export: usize,
    pub exported: u32,
    pub found: usize,
    pub online: bool,
    pub feed: Feed,
    pub baskets: Baskets,
    pub queue: Queue,
    pub playlist: Playlist,
    pub contacts: Contacts,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            view: 0,
            depth: PATH.len() - 1,
            unread: 3,
            step: 2,
            layers: LAYERS,
            layer_order: ReorderState::default(),
            chord: ChordState::new(Some(KeyChord::new(zelazo_app::Key::F(5), Modifiers::NONE))),
            new_menu: MenuButtonState::default(),
            export_menu: MenuButtonState::default(),
            export: 0,
            exported: 0,
            found: 9,
            online: false,
            feed: Feed::default(),
            baskets: Baskets::default(),
            queue: Queue::default(),
            playlist: Playlist::default(),
            contacts: Contacts::default(),
        }
    }
}

impl Marks {
    pub fn update(&mut self, msg: MarkMsg) -> Task<Msg> {
        match msg {
            MarkMsg::View(view) => self.view = view,
            MarkMsg::Up(depth) => self.depth = depth,
            MarkMsg::Arrived => self.unread += ARRIVED,
            MarkMsg::Read => self.unread = 0,
            MarkMsg::Step(step) => self.step = step,
            MarkMsg::New(input) => drop(self.new_menu.apply(input)),
            MarkMsg::Export(input) => {
                if let Some(format) = self.export_menu.apply(input) {
                    self.export = format;
                    self.exported += 1;
                }
            }
            MarkMsg::ExportAgain => self.exported += 1,
            MarkMsg::Found(page) => self.found = page,
            MarkMsg::Online(online) => self.online = online,
            MarkMsg::Chord(input) => drop(self.chord.apply(input)),
            MarkMsg::Layers(input) => {
                if let Some(moved) = self.layer_order.apply(input, self.layers.len()) {
                    moved.apply(&mut self.layers);
                }
            }
            MarkMsg::Feed(msg) => return self.feed.update(msg),
            MarkMsg::Baskets(msg) => self.baskets.update(msg),
            MarkMsg::Queue(msg) => self.queue.update(msg),
            MarkMsg::Playlist(msg) => self.playlist.update(msg),
        }
        Task::none()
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
        let inbox = with_rich_tooltip(cx, "inbox", inbox, "Every message counts as read", || {
            row(
                cx,
                "inbox-hint",
                Space::Sm,
                [
                    label("inbox-hint-text", "Every message counts as read"),
                    key_caps(cx, "inbox-hint-keys", MARK_READ),
                ],
            )
        });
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
        vec![
            views,
            menus(cx, marks),
            path,
            pages(cx, marks),
            notices(cx, marks),
            steps(cx, marks),
            badges,
            people(cx),
            counts,
            loading(cx),
            marks.feed.view(cx),
            marks.baskets.view(cx),
            marks.queue.view(cx),
            marks.playlist.view(cx),
            marks.contacts.view(cx),
            shortcuts(cx, marks),
            layers(cx, marks),
        ]
    }
}

fn menus(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
    let kinds = [
        MenuItem::new("Folder").access_key('f'),
        MenuItem::new("Text file").access_key('t'),
        MenuItem::new("Link").access_key('l').divided(),
    ];
    let new = menu_button(cx, "new", "New", kinds, marks.new_menu)
        .access_key('n')
        .on_input(|input| Msg::Mark(MarkMsg::New(input)));
    let format = EXPORTS.get(marks.export).copied().unwrap_or_default();
    let export = menu_button(cx, "export", format!("Export as {format}"), EXPORTS, marks.export_menu)
        .kind(ButtonKind::Primary)
        .access_key('e')
        .split(Msg::Mark(MarkMsg::ExportAgain), "Other formats", |input| {
            Msg::Mark(MarkMsg::Export(input))
        });
    let count = muted("exported", format!("exported {} times", marks.exported));
    group_box(
        cx,
        "menus-box",
        "Buttons with a menu",
        [row_wrap(cx, "menus-row", Space::Lg, [new, export, count])],
    )
}

fn people(cx: &ViewCx) -> Element<Msg> {
    let circles = PEOPLE.iter().enumerate().map(|(index, name)| {
        let side = if index == 0 { LARGE_AVATAR } else { LIST_AVATAR };
        avatar(cx, &format!("person-{index}"), *name, side, None)
    });
    group_box(
        cx,
        "people",
        "Avatars",
        [row_wrap(cx, "people-row", Space::Sm, circles)],
    )
}

fn pages(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
    let found = pagination(cx, "found", "Pages found", (FOUND, marks.found), |page| {
        Msg::Mark(MarkMsg::Found(page))
    });
    group_box(cx, "found-box", "Pages", [found])
}

fn notices(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
    let offline = (!marks.online).then(|| {
        let connect = button(cx, "offline-connect", "Connect")
            .secondary()
            .on_press(Msg::Mark(MarkMsg::Online(true)));
        let text = "No connection. Changes are kept here and sent later.";
        banner(cx, "offline", BadgeKind::Warning, text).child(connect)
    });
    let title = "No messages";
    let text = "Messages you get while connected are listed here.";
    let nothing = status_page(cx, "no-messages", None, title, text);
    let nothing = if marks.online {
        nothing.child(
            button(cx, "no-messages-leave", "Disconnect")
                .secondary()
                .on_press(Msg::Mark(MarkMsg::Online(false))),
        )
    } else {
        nothing
    };
    let parts = offline.into_iter().chain([nothing]);
    group_box(cx, "notices-box", "A banner and an empty list", parts)
}

fn steps(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
    let steps = stepper(cx, "import", "Import", STEPS, marks.step, |step| {
        Msg::Mark(MarkMsg::Step(step))
    });
    let next = button(cx, "import-next", "Next")
        .disabled(marks.step >= STEPS.len())
        .on_press(Msg::Mark(MarkMsg::Step(marks.step + 1)));
    let next = row(cx, "import-buttons", Space::Sm, [next]);
    group_box(cx, "import-box", "Steps", [steps, next])
}

fn loading(cx: &ViewCx) -> Element<Msg> {
    let lines = column(
        cx,
        "loading-lines",
        Space::Sm,
        [
            skeleton("loading-title", Dimension::Px(180.0), 16.0),
            skeleton("loading-text", Dimension::Px(320.0), 12.0),
        ],
    )
    .map_node(|mut node| {
        node.layout.min_size.width = Dimension::Px(0.0);
        node
    });
    let card = row(
        cx,
        "loading",
        Space::Md,
        [skeleton("loading-picture", Dimension::Px(48.0), 48.0), lines],
    );
    group_box(cx, "loading-box", "Loading", [card.named("Loading")])
}

fn layers(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
    let rows = marks.layers.map(|name| ReorderRow {
        id: name.to_owned(),
        name: name.to_owned(),
        content: label(&format!("layer-{name}"), name),
    });
    let list = reorder_list(
        cx,
        "layers",
        "Layers",
        cx.line_box(LAYER_HEIGHT),
        rows,
        &marks.layer_order,
        |input| Msg::Mark(MarkMsg::Layers(input)),
    );
    group_box(cx, "layers-box", "Reorderable list", [list])
}

fn shortcuts(cx: &ViewCx, marks: &Marks) -> Element<Msg> {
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
    let own = [
        label("chord-label", "Your own"),
        chord_field(cx, "chord", "Your own", &marks.chord, |input| {
            Msg::Mark(MarkMsg::Chord(input))
        }),
    ];
    let rows = [
        row_wrap(cx, "keys-row", Space::Md, keys),
        row_wrap(cx, "chord-row", Space::Md, own),
    ];
    group_box(cx, "keys", "Shortcuts", rows)
}
