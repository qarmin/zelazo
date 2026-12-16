//! The data the spikes show (`spikes/common/src/data.rs`), made by the same algorithm so the common scenarios draw
//! the same thing: the rows of the million-row list and the source-like text of the editor.

use std::fmt::Write as _;

use zelazo_app::{Element, ViewCx};
use zelazo_ir::{
    Align, Dimension, FlexDirection, Justify, LayoutStyle, Size, Style, TextAlign, Token,
    tokens::{radius, typography},
};
use zelazo_widgets::{progress_bar, virtual_list};

use crate::{
    Msg,
    cases::{UiKind, widget},
    scenes::{LIST, ROWS, fixed},
};

pub const TEXT_BYTES: usize = 5_000_000;
const ROW: f32 = 24.0;
const COLUMNS: [(&str, f32); 4] = [("#", 90.0), ("name", 220.0), ("value", 120.0), ("status", 100.0)];

#[derive(Clone, Copy)]
enum Status {
    Ok,
    Warn,
    Error,
    Idle,
}

impl Status {
    const fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Idle => "IDLE",
        }
    }

    const fn color(self) -> &'static str {
        match self {
            Self::Ok => "#2ea043",
            Self::Warn => "#d29922",
            Self::Error => "#da3633",
            Self::Idle => "#6e7681",
        }
    }
}

struct Row {
    name: String,
    value: f64,
    status: Status,
    progress: f32,
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

fn row(index: usize) -> Row {
    let hash = mix(index as u64 + 1);
    Row {
        name: format!("item-{index:07}-{:04x}", hash & 0xffff),
        value: (hash >> 16) as f64 % 100_000.0 / 100.0,
        status: match (hash >> 8) & 3 {
            0 => Status::Ok,
            1 => Status::Warn,
            2 => Status::Error,
            _ => Status::Idle,
        },
        progress: ((hash >> 40) % 1000) as f32 / 1000.0,
    }
}

/// Source-code-like text of about `bytes` bytes, about 50 bytes a line.
pub fn text(bytes: usize) -> String {
    const WORDS: [&str; 16] = [
        "let", "fn", "struct", "impl", "match", "return", "value", "buffer", "frame", "stream", "Result", "Option",
        "unsafe", "async", "await", "self",
    ];
    let mut out = String::with_capacity(bytes + 128);
    let mut line = 0_u64;
    while out.len() < bytes {
        line += 1;
        let hash = mix(line);
        out.push_str(&" ".repeat((hash & 3) as usize * 4));
        let words = 3 + (hash >> 4) % 6;
        for word in 0..words {
            out.push_str(
                WORDS
                    .get(mix(hash.wrapping_add(word)) as usize % WORDS.len())
                    .unwrap_or(&""),
            );
            out.push(if word + 1 == words { ';' } else { ' ' });
        }
        let _ = writeln!(out, " // line {line} é ż 日本");
    }
    out
}

fn cells(key: &str, texts: [String; 3], status: Element<Msg>, progress: Element<Msg>) -> Element<Msg> {
    let cells = COLUMNS
        .iter()
        .zip(texts)
        .enumerate()
        .map(|(column, (&(_, width), text))| {
            let cell = Element::text(format!("{key}-{column}"), text).layout(LayoutStyle {
                size: fixed(width, ROW),
                shrink: 0.0,
                ..LayoutStyle::default()
            });
            if column == 2 {
                cell.style(Style::default().text_align(TextAlign::End))
            } else {
                cell
            }
        });
    let status = Element::container(format!("{key}-status-cell"))
        .layout(LayoutStyle {
            size: fixed(COLUMNS[3].1, ROW),
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(status);
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            direction: FlexDirection::Row,
            gap: 8.0,
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Px(ROW),
            },
            ..LayoutStyle::default()
        })
        .with_children(cells)
        .child(status)
        .child(progress)
}

fn chip(key: &str, status: Status) -> Element<Msg> {
    Element::container(key.to_owned())
        .layout(LayoutStyle {
            size: fixed(56.0, 18.0),
            justify: Justify::Center,
            align_items: Align::Center,
            ..LayoutStyle::default()
        })
        .style(Style {
            fill: Some(Token::new(status.color())),
            radius: Some(Token::new(radius::SM)),
            ..Style::default()
        })
        .child(Element::text(format!("{key}-label"), status.label()).style(Style {
            typography: Some(Token::new(typography::CAPTION)),
            ..Style::default()
        }))
}

fn list_row(index: usize) -> Element<Msg> {
    let row = row(index);
    let key = format!("row-{index}");
    let progress = Element::container(format!("{key}-progress"))
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            justify: Justify::Center,
            grow: 1.0,
            ..LayoutStyle::default()
        })
        .child(progress_bar(&format!("{key}-bar"), "progress", row.progress));
    let texts = [index.to_string(), row.name, format!("{:.2}", row.value)];
    cells(&key, texts, chip(&format!("{key}-status"), row.status), progress)
}

const STILL_LABELS: usize = 7;

/// About 20 assorted widgets that never change, as the spikes' idle screen.
pub fn still(cx: &ViewCx) -> Element<Msg> {
    let options: Vec<String> = (0..3).map(|choice| format!("choice {choice}")).collect();
    let kinds = [
        UiKind::Button,
        UiKind::Button,
        UiKind::Button,
        UiKind::Button,
        UiKind::Checkbox,
        UiKind::Checkbox,
        UiKind::Switch,
        UiKind::Slider,
        UiKind::Slider,
        UiKind::TextInput,
        UiKind::TextInput,
        UiKind::Progress,
        UiKind::Dropdown,
    ];
    let widgets = kinds
        .into_iter()
        .enumerate()
        .map(|(index, kind)| widget(cx, kind, index, format!("{} {index}", kind.name()), &options));
    let labels = (0..STILL_LABELS)
        .map(|index| Element::text(format!("still-label-{index}"), format!("static label number {index}")));
    Element::container("still")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            align_items: Align::Start,
            gap: 6.0,
            ..LayoutStyle::default()
        })
        .with_children(widgets)
        .with_children(labels)
}

/// The million rows of `spike_common::data::row` as a table: a header and the index, name, value, a coloured status
/// chip and a progress bar on every row.
pub fn million(cx: &ViewCx, height: f32) -> Element<Msg> {
    let titles = [COLUMNS[0].0, COLUMNS[1].0, COLUMNS[2].0].map(str::to_owned);
    let header = cells(
        "list-header",
        titles,
        Element::text("list-header-status", COLUMNS[3].0),
        Element::text("list-header-progress", "progress"),
    );
    Element::container("list-page")
        .layout(LayoutStyle {
            direction: FlexDirection::Column,
            ..LayoutStyle::default()
        })
        .child(header)
        .child(
            virtual_list(cx, LIST, "A million rows", ROWS, ROW)
                .height(height - ROW)
                .build(list_row),
        )
}
