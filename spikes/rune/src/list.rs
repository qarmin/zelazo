use std::borrow::Cow;
use std::time::Duration;

use rune::{Align, AppSpec, Color, Cx, El, GrowthSpec, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Cell, Kit, SortDir, Table, TableColumn, TableState};
use spike_common::data;

use crate::{WINDOW, args, harness};

const ROW_H: f32 = 28.0;
const CHROME_H: f32 = 36.0 + 30.0;

struct List {
    raw: bool,
    selected: Option<usize>,
    version: u32,
    table: TableState,
    rows: usize,
    order: Option<Vec<u32>>,
    sorted_ms: Option<f64>,
}

impl List {
    fn at(&self, i: usize) -> usize {
        self.order.as_ref().map_or(i, |o| o[i] as usize)
    }
}

fn init() -> List {
    let raw = std::env::var("SPIKE_RUNE_LIST").is_ok_and(|v| v == "raw");
    harness::note("list_mode", if raw { "raw El::virtual_rows + virtual_rows_version (own header)" } else { "rune_kit::Table (stock)" });
    List { raw, selected: None, version: 0, table: TableState::new().key("list"), rows: args().rows, order: None, sorted_ms: None }
}

fn color([r, g, b]: [u8; 3]) -> Color {
    rune::color::hex(&format!("#{r:02x}{g:02x}{b:02x}")).unwrap_or(Color::WHITE)
}

fn chip(r: &data::Row) -> El {
    let c = color(r.status.rgb());
    el().px(8.0).py(2.0).radius(8.0).fill(c.alpha(0.25)).child(text(r.status.label()).color(c))
}

fn bar(r: &data::Row) -> El {
    el().w(120.0).h(6.0).radius(3.0).fill(Color::WHITE.alpha(0.12)).child(el().w(120.0 * r.progress).h(6.0).radius(3.0).fill(color([88, 130, 255])))
}

fn raw_cell(s: &List, i: usize, id: &str, k: &Kit) -> El {
    let r = data::row(s.at(i));
    match id {
        "idx" => text(r.id.to_string()).font(k.ty.mono).color(k.c.text_muted),
        "name" => text(r.name).font(k.ty.text_small).color(k.c.text_base).truncate(),
        "value" => text(format!("{:.2}", r.value)).font(k.ty.mono).color(k.c.text_base).align(Align::End),
        "status" => chip(&r),
        _ => bar(&r),
    }
}

fn cell(s: &List, i: usize, col: &str) -> Cell {
    let r = data::row(s.at(i));
    match col {
        "idx" => Cell::text(r.id.to_string()).mono().muted(),
        "name" => Cell::text(r.name),
        "value" => Cell::text(format!("{:.2}", r.value)).mono(),
        "status" => Cell::el(chip(&r)),
        _ => Cell::el(bar(&r)),
    }
}

const WIDTHS: [(&str, &str, f32); 5] = [("idx", "#", 90.0), ("name", "Name", 0.0), ("value", "Value", 120.0), ("status", "Status", 120.0), ("progress", "Progress", 160.0)];

fn sized(e: El, w: f32) -> El {
    if w == 0.0 { e.w(0.0).grow(1.0).shrink() } else { e.w(w) }
}

fn raw_table(s: &List, k: &Kit) -> El {
    let kc = k.clone();
    let mut header = row().w_full().h(30.0).center_y().px(10.0);
    for (id, title, w) in WIDTHS {
        let t = text(title).font(k.ty.text_small_medium).color(k.c.text_muted);
        let h = sized(el().key(format!("h-{id}")).child(t), w);
        header = header.child(if id == "idx" || id == "value" || id == "name" {
            h.on_press(move |s: &mut List| {
                let dir = if s.sorted_ms.is_some() { SortDir::Descending } else { SortDir::Ascending };
                sort(s, id, dir);
                s.version += 1;
            })
        } else {
            h
        });
    }
    let sel = k.c.border_focus.alpha(0.3);
    let rows = col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows_version(s.version).virtual_rows(
        s.rows,
        ROW_H,
        |s: &List, i| Cow::Owned(s.at(i).to_string()),
        move |s: &List, i| {
            let id = s.at(i);
            let mut r = row().w_full().h(ROW_H).center_y().px(10.0).on_press(move |s: &mut List| s.selected = Some(id));
            if s.selected == Some(id) {
                r = r.fill(sel);
            }
            for (cid, _, w) in WIDTHS {
                let c = raw_cell(s, i, cid, &kc);
                r = r.child(sized(row().center_y().child(c), w).clip_soft(0.0));
            }
            r
        },
    );
    col().key("list").w_full().child(header).child(
        col().key("viewport").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(rows),
    )
}

fn view(s: &List, cx: &mut Cx<List>) -> El {
    let k = &Kit::neutral(cx.system_dark());
    if s.raw {
        return crate::debug::wrap(col().w_full().h_full().fill(k.c.bg_base).child(text(format!("{} rows{}", s.rows, s.sorted_ms.map_or(String::new(), |ms| format!(", sorted in {ms:.0} ms")))).font(k.ty.ui).color(k.c.text_base).h(36.0).px(12.0)).child(raw_table(s, k).grow(1.0).min_h(0.0)));
    }
    let table = Table::new(
        |s: &List| &s.table,
        |s: &mut List| &mut s.table,
        |s: &List| s.rows,
        |s: &List, i| Cow::Owned(s.at(i).to_string()),
    )
    .column(TableColumn::new("idx", "#").width(90.0).sortable())
    .column(TableColumn::new("name", "Name").flex(2.0).sortable())
    .column(TableColumn::new("value", "Value").width(120.0).align(Align::End).sortable())
    .column(TableColumn::new("status", "Status").width(120.0))
    .column(TableColumn::new("progress", "Progress").width(160.0))
    .cell(cell)
    .on_sort(|s: &mut List, col: &str, dir: SortDir, _| sort(s, col, dir))
    .zebra(true)
    .name("rows")
    .build(s, k);
    crate::debug::wrap(col().w_full().h_full().fill(k.c.bg_base).child(
        text(format!("{} rows{}", s.rows, s.sorted_ms.map_or(String::new(), |ms| format!(", sorted in {ms:.0} ms")))).font(k.ty.ui).color(k.c.text_base).h(36.0).px(12.0),
    ).child(table.grow(1.0).min_h(0.0)))
}

fn sort(s: &mut List, column: &str, dir: SortDir) {
    let t = std::time::Instant::now();
    let mut idx: Vec<u32> = (0..s.rows as u32).collect();
    match column {
        "value" => {
            let v: Vec<f64> = (0..s.rows).map(|i| data::row(i).value).collect();
            idx.sort_by(|&a, &b| dir.apply(v[a as usize].total_cmp(&v[b as usize])));
        }
        "name" => {
            let n: Vec<String> = (0..s.rows).map(|i| data::row(i).name).collect();
            idx.sort_by(|&a, &b| dir.apply(n[a as usize].cmp(&n[b as usize])));
        }
        _ => idx.sort_by(|&a, &b| dir.apply(a.cmp(&b))),
    }
    s.order = Some(idx);
    s.sorted_ms = Some(t.elapsed().as_secs_f64() * 1e3);
}

fn poll(_: &mut List, _: f64, tx: &mut Tx) -> bool {
    let a = args();
    let t = harness::elapsed();
    let total = a.duration.as_secs_f64();
    let scroll_end = (total - 3.0).max(1.0);
    let due;
    if t < scroll_end {
        due = harness::frame_begin("scroll");
        let content = a.rows as f32 * ROW_H;
        let max = (content - (WINDOW.1 - CHROME_H)).max(0.0);
        tx.scroll_to_instant("list/viewport", 0.0, data::scroll_fraction(t) as f32 * max);
        tx.wake_after(Duration::from_millis(8));
    } else {
        due = harness::frame_begin("idle_after");
        harness::wake_at_end(a, tx);
    }
    if harness::done(a, t) {
        harness::finish(a, &[]);
        tx.quit();
    }
    due
}

pub fn run() {
    harness::note("virtualization", "rune_kit::Table -> El::virtual_rows (index built); first commit calls row_id for every row");
    crate::run(AppSpec { poll: Some(poll), ..AppSpec::new("list", WINDOW, init, view) });
}
