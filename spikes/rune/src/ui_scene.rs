use std::time::Duration;

use rune::tok::space;
use rune::{AppSpec, Color, Cx, El, ScrollSpec, TextEdit, Tx, col, el, row, text};
use rune_kit::{Button, Checkbox, Kit, Progress, Select, SelectAppearance, Switch, TextInput};
use spike_common::{UiKind, UiMode, page_at, widget_text};

use crate::{WINDOW, args, form, harness};

const PER_ROW: usize = 12;

/// Cards are wide: seven of them fill the 1600 px window.
fn per_row(kind: UiKind) -> usize {
    if kind == UiKind::Card { 7 } else { PER_ROW }
}

/// The `ui` scenario: a page of `--count` widgets of one kind with something changing every frame, see `UiMode`.
pub struct UiScene {
    frame: u64,
    page: usize,
    texts: Vec<TextEdit>,
    volume: f32,
    keys: Vec<&'static str>,
}

fn init() -> UiScene {
    let count = args().count;
    let keys = (0..count).map(|index| &*Box::leak(format!("w-{index}").into_boxed_str())).collect();
    UiScene { frame: 0, page: 0, texts: (0..count).map(|_| TextEdit::new("text")).collect(), volume: 0.3, keys }
}

fn poll(s: &mut UiScene, _: f64, tx: &mut Tx) -> bool {
    let a = args();
    let t = harness::elapsed();
    s.frame += 1;
    let page = page_at(a.ui_mode, t);
    let switched = a.ui_mode == UiMode::Switch && page != s.page;
    s.page = page;
    harness::frame_begin(if switched { "after_switch" } else { "steady" });
    if harness::done(a, t) {
        harness::finish(a, &[]);
        tx.quit();
    }
    tx.wake_after(Duration::from_millis(1));
    true
}

fn widget(s: &UiScene, k: &Kit, kind: UiKind, index: usize, label: String) -> El {
    match kind {
        UiKind::Label => text(label).color(k.c.text_base),
        UiKind::Button => Button::new(label).build(k),
        UiKind::Checkbox => Checkbox::new(index % 2 == 0).label(label).on_toggle(|_: &mut UiScene| {}).build(k),
        UiKind::TextEdit => TextInput::new(&s.texts[index]).on_edit(|s: &mut UiScene| &mut s.texts[0]).width(Some(120.0)).build(k),
        UiKind::Slider => form::slider::<UiScene>(s.keys[index], s.volume, k, |s| &mut s.volume),
        UiKind::Progress => el().w(100.0).child(Progress::new(Some((index % 10) as f32 / 10.0)).build(k)),
        UiKind::Switch => Switch::new(index % 2 == 0).label(label).on_toggle(|_: &mut UiScene| {}).build(k),
        UiKind::Card => col()
            .gap(space::S2)
            .padding(6.0)
            .w(210.0)
            .fill(rune::color::hex(&format!("#{:02x}2a30", 40 + (index % 8) * 4)).unwrap_or(Color::WHITE))
            .child(
                row()
                    .gap(space::S2)
                    .child(el().w(12.0).min_h(12.0).fill(rune::color::hex(&format!("#{:02x}{:02x}a0", index * 37 % 255, index * 91 % 255)).unwrap_or(Color::WHITE)))
                    .child(text(label).color(k.c.text_base)),
            )
            .child(text("a short description of the card").color(k.c.text_base))
            .child(
                row()
                    .gap(space::S2)
                    .child(Checkbox::new(index % 2 == 0).label("on".to_owned()).on_toggle(|_: &mut UiScene| {}).build(k))
                    .child(Button::new("open".to_owned()).build(k)),
            )
            .child(el().w(190.0).child(Progress::new(Some((index % 10) as f32 / 10.0)).build(k))),
        UiKind::Combo => Select::new(s.keys[index], &[label.as_str(), "choice 1", "choice 2"])
            .appearance(SelectAppearance::Field)
            .width(110.0)
            .current(Some(&label))
            .build(k, &mut Vec::new()),
    }
}

fn view(s: &UiScene, cx: &mut Cx<UiScene>) -> El {
    let k = &Kit::neutral(cx.system_dark());
    let a = args();
    let t = harness::elapsed();
    let (mode, count) = (a.ui_mode, a.count);
    let kind = if mode == UiMode::Switch && page_at(mode, t) == 1 { UiKind::Label } else { a.ui_kind };
    let progress = if mode == UiMode::Progress { (t * 0.5 % 1.0) as f32 } else { 0.4 };
    let per_row = per_row(kind);
    let rows = (0..count.div_ceil(per_row)).map(|line| {
        row().gap(space::S2).children((line * per_row..count.min((line + 1) * per_row)).map(|index| widget(s, k, kind, index, widget_text(mode, kind, index, s.frame))))
    });
    let shade = if mode == UiMode::Full { (s.frame * 5 % 60) as f32 / 255.0 } else { 0.0 };
    col()
        .gap(space::S2)
        .padding(8.0)
        .fill(rune::color::hex(&format!("#{:02x}1820", 20 + (shade * 255.0) as u8)).unwrap_or(Color::WHITE))
        .child(row().gap(space::S3).child(text(format!("frame {}", s.frame)).color(k.c.text_base)).child(el().w(200.0).child(Progress::new(Some(progress)).build(k))))
        .child(col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).gap(space::S2).children(rows))
}

pub fn run() {
    crate::run(AppSpec { poll: Some(poll), ..AppSpec::new("ui", WINDOW, init, view) });
}
