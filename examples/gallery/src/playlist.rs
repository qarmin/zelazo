//! What a player is made of: buttons that stay pressed in, a seek bar as wide as its row and a list the user puts in
//! order by the pointer, a finger on the grips or Alt with the arrows.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Dimension, Role};
use zelazo_widgets::{
    ListInput, ListOutcome, ListState, button, group_box, label, muted, row, row_grip, row_wrap, slider, virtual_list,
};

use crate::{Msg, fit, marks_page::MarkMsg};

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 162.0;
const ROW_HEIGHT: f32 = 32.0;
const SONGS: [&str; 8] = [
    "Prelude", "Nocturne", "Waltz", "Mazurka", "Ballade", "Scherzo", "Etude", "Rondo",
];
const SECONDS: f64 = 214.0;
const MINUTE: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub enum PlaylistMsg {
    Songs(ListInput),
    Seek(f64),
    Repeat,
    Shuffle,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub songs: Vec<&'static str>,
    pub list: ListState,
    pub at: f64,
    pub repeats: bool,
    pub shuffles: bool,
}

impl Default for Playlist {
    fn default() -> Self {
        Self {
            songs: SONGS.to_vec(),
            list: ListState::default(),
            at: SECONDS / 3.0,
            repeats: true,
            shuffles: false,
        }
    }
}

impl Playlist {
    pub(crate) fn update(&mut self, msg: PlaylistMsg) {
        match msg {
            PlaylistMsg::Songs(input) => {
                if let ListOutcome::Moved(moved) = self.list.apply(input) {
                    moved.apply(&mut self.songs);
                }
            }
            PlaylistMsg::Seek(at) => self.at = at,
            PlaylistMsg::Repeat => self.repeats = !self.repeats,
            PlaylistMsg::Shuffle => self.shuffles = !self.shuffles,
        }
    }

    pub(crate) fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let toggle = |key: &str, text: &str, on: bool, msg: PlaylistMsg| {
            button(cx, key, text)
                .ghost()
                .toggled(on)
                .on_press(Msg::Mark(MarkMsg::Playlist(msg)))
        };
        let modes = row_wrap(
            cx,
            "playlist-modes",
            Space::Sm,
            [
                toggle("playlist-repeat", "Repeat", self.repeats, PlaylistMsg::Repeat),
                toggle("playlist-shuffle", "Shuffle", self.shuffles, PlaylistMsg::Shuffle),
            ],
        );
        let seek = row(
            cx,
            "playlist-seek-row",
            Space::Sm,
            [
                muted("playlist-at", clock(self.at)),
                slider("playlist-seek", "Position", self.at, 0.0..=SECONDS)
                    .fills(cx)
                    .on_change(|at| Msg::Mark(MarkMsg::Playlist(PlaylistMsg::Seek(at)))),
                muted("playlist-length", clock(SECONDS)),
            ],
        );
        group_box(cx, "playlist-box", "A list put in order", [modes, seek, self.songs(cx)]).map_node(|mut node| {
            node.layout.size.width = Dimension::Px(fit::width(cx, WIDTH));
            node
        })
    }

    fn songs(&self, cx: &ViewCx) -> Element<Msg> {
        let song = |index: usize| self.songs.get(index).copied().unwrap_or_default();
        virtual_list(cx, "playlist", "Playlist", self.songs.len(), cx.line_box(ROW_HEIGHT))
            .height(HEIGHT)
            .reorderable(true)
            .build_keyed_many(
                &self.list,
                song,
                |index| {
                    let song = song(index);
                    let key = |part: &str| format!("playlist-{part}-{song}");
                    row(
                        cx,
                        &key("item"),
                        Space::Sm,
                        [row_grip(key("grip")), label(&key("title"), song)],
                    )
                    .role(Role::ListItem)
                    .grow()
                },
                |input| Msg::Mark(MarkMsg::Playlist(PlaylistMsg::Songs(input))),
            )
    }
}

fn clock(seconds: f64) -> String {
    format!("{:.0}:{:02.0}", (seconds / MINUTE).floor(), (seconds % MINUTE).floor())
}
