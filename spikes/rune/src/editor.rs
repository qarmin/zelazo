use std::borrow::Cow;
use std::time::Duration;

use rune::{AppSpec, Cx, El, Family, GrowthSpec, Key, KeyEvent, Mods, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use rune_kit::Kit;
use spike_common::data::{self, TYPING_CPS, TYPING_TEXT};

use crate::{WINDOW, args, harness};

const LINE_H: f32 = 18.0;
const VIEWPORT_H: f32 = WINDOW.1;

enum Doc {
    Stock(TextEdit),
    Lines { lines: Vec<String>, line: usize, col: usize, version: u32 },
}

struct Editor {
    doc: Doc,
    n_lines: usize,
    typed: usize,
}

fn mono() -> TextStyle {
    TextStyle::new(13.0, 400.0).family(Family::SystemMono).lh(LINE_H)
}

fn init() -> Editor {
    let a = args();
    let virtual_mode = !std::env::var("SPIKE_RUNE_EDITOR").is_ok_and(|v| v == "stock");
    let t = std::time::Instant::now();
    let body = data::text(a.text_bytes);
    harness::note("text_generate_ms", format!("{:.0}", t.elapsed().as_secs_f64() * 1e3));
    let n_lines = body.bytes().filter(|&b| b == b'\n').count();
    let mid = n_lines / 2;
    let doc = if virtual_mode {
        harness::note("editor_mode", "custom virtualized: Vec<String> lines in El::virtual_rows, own caret and key handling");
        Doc::Lines { lines: body.lines().map(String::from).collect(), line: mid, col: 10, version: 0 }
    } else {
        harness::note("editor_mode", "stock: rune::text_input (multi-line TextEdit) in a scroll viewport");
        let mut edit = TextEdit::new(body);
        let offset = edit.text.match_indices('\n').nth(mid).map_or(0, |(i, _)| i + 1);
        edit.anchor = offset;
        edit.focus = offset;
        edit.focused = true;
        Doc::Stock(edit)
    };
    harness::note("lines", n_lines);
    Editor { doc, n_lines, typed: 0 }
}

fn view(s: &Editor, cx: &mut Cx<Editor>) -> El {
    let k = &Kit::neutral(cx.system_dark());
    let body = match &s.doc {
        Doc::Stock(edit) => col().w_full().px(16.0).py(8.0).child(
            text_input(edit, mono()).key("editor").w_full().on_edit(|s: &mut Editor| match &mut s.doc {
                Doc::Stock(e) => e,
                Doc::Lines { .. } => unreachable!("stock view only"),
            }).on_submit(|s: &mut Editor, _| {
                if let Doc::Stock(e) = &mut s.doc {
                    e.insert("\n");
                }
            }),
        ),
        Doc::Lines { lines, line, col: c, version } => {
            let caret_color = k.c.border_focus;
            let (text_color, gutter_color) = (k.c.text_base, k.c.text_muted);
            let (cl, cc) = (*line, *c);
            col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows_version(*version).virtual_rows(
                lines.len(),
                LINE_H,
                |_: &Editor, i| Cow::Owned(i.to_string()),
                move |s: &Editor, i| {
                    let Doc::Lines { lines, .. } = &s.doc else { unreachable!("virtual view only") };
                    let gutter = text(format!("{:>6}", i + 1)).font(mono()).color(gutter_color).w(64.0);
                    let mut r = row().w_full().h(LINE_H).child(gutter);
                    let l = &lines[i];
                    if i == cl {
                        let at = l.char_indices().nth(cc).map_or(l.len(), |(b, _)| b);
                        r = r
                            .child(text(l[..at].to_string()).font(mono()).color(text_color))
                            .child(el().key("caret").w(1.5).h(LINE_H - 2.0).fill(caret_color).ime_cursor())
                            .child(text(l[at..].to_string()).font(mono()).color(text_color));
                    } else {
                        r = r.child(text(l.clone()).font(mono()).color(text_color));
                    }
                    r
                },
            )
        }
    };
    crate::debug::wrap(col().w_full().h_full().fill(k.c.bg_base).child(
        col().key("viewport").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body),
    ))
}

fn on_key(s: &mut Editor, ev: &KeyEvent, _: &mut Tx) -> bool {
    let Doc::Lines { lines, line, col: c, version } = &mut s.doc else { return false };
    let l = &mut lines[*line];
    let at = l.char_indices().nth(*c).map_or(l.len(), |(b, _)| b);
    match &ev.key {
        Key::Text(t) if !ev.mods.cmd && !ev.mods.ctrl => {
            l.insert_str(at, t);
            *c += t.chars().count();
        }
        Key::Enter => {
            let rest = l.split_off(at);
            lines.insert(*line + 1, rest);
            *line += 1;
            *c = 0;
            *version += 1;
        }
        Key::Backspace if *c > 0 => {
            let prev = l.char_indices().nth(*c - 1).map_or(0, |(b, _)| b);
            l.replace_range(prev..at, "");
            *c -= 1;
        }
        _ => return false,
    }
    true
}

fn poll(s: &mut Editor, _: f64, tx: &mut Tx) -> bool {
    let a = args();
    let Some(t) = harness::since_first_frame() else {
        harness::frame_begin("load");
        tx.wake_after(Duration::from_millis(50));
        return false;
    };
    let total = a.duration.as_secs_f64();
    let scroll_end = total * 0.4;
    let typing_end = scroll_end + TYPING_TEXT.chars().count() as f64 / TYPING_CPS;
    let mut changed = false;
    if t < scroll_end {
        changed = harness::frame_begin("scroll");
        let max = (s.n_lines as f32 * LINE_H - VIEWPORT_H).max(0.0);
        tx.scroll_to_instant("viewport", 0.0, data::scroll_fraction(t) as f32 * max);
        tx.wake_after(Duration::from_millis(8));
    } else if t < typing_end {
        changed |= harness::frame_begin("typing");
        if std::env::var_os("SPIKE_RUNE_TRACE").is_some() {
            eprintln!("typing poll t={t:.3} typed={}", s.typed);
        }
        if s.typed == 0 {
            if let Doc::Lines { line, .. } = &s.doc {
                tx.scroll_to_instant("viewport", 0.0, (*line as f32 * LINE_H - VIEWPORT_H / 2.0).max(0.0));
            }
        }
        let due = (((t - scroll_end) * TYPING_CPS) as usize + 1).min(TYPING_TEXT.chars().count());
        while s.typed < due {
            let c = TYPING_TEXT.chars().nth(s.typed).map(String::from).unwrap_or_default();
            tx.send_key(KeyEvent { key: Key::Text(c), mods: Mods::default() });
            s.typed += 1;
            changed = true;
        }
        tx.wake_after(Duration::from_millis(10));
    } else {
        changed = harness::frame_begin("idle_after");
        if t < typing_end + 0.2 {
            tx.wake_after(Duration::from_secs_f64((total - t).max(0.0)));
        }
    }
    if harness::done(a, t) {
        harness::note("typed_chars", s.typed);
        harness::finish(a, &[]);
        tx.quit();
    }
    changed
}

pub fn run() {
    crate::run(AppSpec { poll: Some(poll), on_key: Some(on_key), ..AppSpec::new("editor", WINDOW, init, view) });
}
