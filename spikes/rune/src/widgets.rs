use rune::tok::space;
use rune::{AppSpec, Color, Cx, El, Image, ImageCache, Pixels, ScrollSpec, Shape, TextEdit, Tx, Waker, canvas, col, el, row, text};
use rune_kit::{Accordion, AccordionItem, Badge, Button, ButtonVariant, Card, Checkbox, Collapsible, Dialog, Kit, List, ListItem, Loader, Progress, RadioGroup, RadioItem, SegmentedControl, Select, Spinner, Switch, TextArea, TextInput};

use crate::form::{self, Form};
use crate::{WINDOW, harness};

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="28" fill="#3b82f6"/><path d="M16 34 L28 46 L48 20" stroke="white" stroke-width="6" fill="none"/></svg>"##;

struct Page {
    form: Form,
    area: TextEdit,
    secret: TextEdit,
    accordion: bool,
    collapsible: bool,
    dialog: bool,
    pixels: Pixels,
    svg: Option<Image>,
}

fn init() -> Page {
    let pixels = Pixels::new();
    let (w, h) = (160u32, 90u32);
    let rgba: Vec<u8> = (0..w * h).flat_map(|i| [((i % w) * 255 / w) as u8, ((i / w) * 255 / h) as u8, 160, 255]).collect();
    pixels.set(w, h, rgba);
    Page { form: Form::default(), area: TextEdit::new("Multi-line\ntext area"), secret: TextEdit::new("hunter2"), accordion: false, collapsible: true, dialog: false, pixels, svg: None }
}

fn setup(s: &mut Page, waker: Waker) {
    let cache = ImageCache::new(waker);
    s.svg = Some(cache.svg(SVG.to_vec(), 64.0, 1.0));
}

fn section(k: &Kit, title: &str, body: El) -> El {
    col().gap(space::S2).child(text(title).font(k.ty.ui_medium).color(k.c.text_base)).child(body)
}

fn chart() -> El {
    let pts: Vec<[f32; 2]> = (0..40).map(|i| [i as f32 * 6.0, 50.0 - 40.0 * (i as f32 * 0.3).sin()]).collect();
    canvas(Shape::new().stroke(pts, 2.0, Color::WHITE).line([0.0, 90.0], [240.0, 90.0], 1.0, rune::LineCap::Butt, Color::WHITE.alpha(0.4))).size(240.0, 100.0)
}

fn view(s: &Page, cx: &mut Cx<Page>) -> El {
    let k = &Kit::neutral(cx.system_dark());
    let mut layer = Vec::new();
    let buttons = row().gap(space::S2).children([ButtonVariant::Neutral, ButtonVariant::Danger, ButtonVariant::Outline, ButtonVariant::Contrast, ButtonVariant::Ghost].map(|v| Button::new(format!("{v:?}")).variant(v).build(k)));
    let radios = RadioGroup::new()
        .item(RadioItem::new("One", s.form.radio == 0).on_select(|s: &mut Page| s.form.radio = 0))
        .item(RadioItem::new("Two", s.form.radio == 1).on_select(|s: &mut Page| s.form.radio = 1))
        .build(k);
    let select = Select::new("mode", &form::MODES)
        .current(s.form.mode.as_deref())
        .open(s.form.select_open)
        .on_toggle(|s: &mut Page| s.form.select_open = !s.form.select_open)
        .on_close(|s: &mut Page| s.form.select_open = false)
        .on_choose(|s: &mut Page, v: &str, _| s.form.mode = Some(v.into()))
        .build(k, &mut layer);
    let list = List::new().item(ListItem::new("First")).item(ListItem::new("Second")).item(ListItem::new("Third")).build(k);
    let accordion = Accordion::new().item(AccordionItem::new("Accordion item").child(text("Hidden body").color(k.c.text_muted)).on_toggle(|s: &mut Page| s.accordion = !s.accordion)).build(k);
    let collapsible = Collapsible::new("Collapsible", s.collapsible).child(text("Collapsed body").color(k.c.text_muted)).on_toggle(|s: &mut Page| s.collapsible = !s.collapsible).build(k);
    if s.dialog {
        Dialog::new("dlg", "Dialog").child(text("A modal dialog")).on_close(|s: &mut Page| s.dialog = false).build(k, &mut layer);
    }
    let body = col()
        .gap(space::S6)
        .padding(24.0)
        .child(section(k, "Buttons", buttons))
        .child(section(k, "Checkbox / Switch / Radio", row().gap(space::S6).child(Checkbox::new(s.form.agree).label("Check").on_toggle(|s: &mut Page| s.form.agree = !s.form.agree).build(k)).child(Switch::new(s.form.wifi).label("Switch").on_toggle(|s: &mut Page| s.form.wifi = !s.form.wifi).build(k)).child(radios)))
        .child(section(k, "Slider (custom, not in kit)", el().child(form_slider(s, k))))
        .child(section(k, "Text input / password / text area", row().gap(space::S3)
            .child(TextInput::new(&s.form.name).on_edit(|s: &mut Page| &mut s.form.name).width(Some(200.0)).build(k))
            .child(TextInput::new(&s.secret).secure().on_edit(|s: &mut Page| &mut s.secret).width(Some(200.0)).build(k))
            .child(TextArea::new(&s.area).rows(4).on_edit(|s: &mut Page| &mut s.area).width(Some(240.0)).build(k))))
        .child(section(k, "Select / segmented", row().gap(space::S3).child(select).child(SegmentedControl::new(&["A", "B", "C"], Some(s.form.segment)).on_pick(|s: &mut Page, i, _| s.form.segment = i).build(k))))
        .child(section(k, "Progress / spinner / loader / badge", row().gap(space::S3).center_y().child(el().w(200.0).child(Progress::new(Some(0.6)).build(k))).child(Spinner::new().build(k)).child(Loader::new().build(k)).child(Badge::new("Badge").build(k))))
        .child(section(k, "Card / list / accordion / collapsible", row().gap(space::S3).child(el().w(240.0).child(Card::new().title("Card", None).child(text("Body")).build(k))).child(list).child(accordion).child(collapsible)))
        .child(section(k, "Image (Pixels) / SVG / canvas shape", row().gap(space::S6).child(el().size(160.0, 90.0).radius(6.0).pixels(&s.pixels)).child(match &s.svg {
            Some(i) => el().size(64.0, 64.0).pixels(i.pixels()),
            None => el().size(64.0, 64.0),
        }).child(chart())))
        .child(section(k, "Dialog", Button::new("Open dialog").on_press(|s: &mut Page| s.dialog = true).build(k)));
    rune_kit::root(crate::debug::wrap(col().w_full().h_full().fill(k.c.bg_base).child(col().key("page").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body))), layer)
}

fn form_slider(s: &Page, k: &Kit) -> El {
    form::slider("volume", s.form.volume, k, |s: &mut Page| &mut s.form.volume)
}

fn poll(_: &mut Page, _: f64, tx: &mut Tx) -> bool {
    let a = crate::args();
    let t = harness::elapsed();
    let due = harness::frame_begin("widgets");
    if harness::done(a, t) {
        harness::finish(a, &[]);
        tx.quit();
    } else {
        harness::wake_at_end(a, tx);
    }
    due
}

pub fn run() {
    crate::run(AppSpec { poll: Some(poll), setup: Some(setup), ..AppSpec::new("widgets", WINDOW, init, view) });
}
