//! Widgets given what an application did not think of: no data, numbers that are none, endless and combining texts, a
//! window with no room.

use zelazo_app::{App, Element, Key, KeyChord, Modifiers, Space, Task, ViewCx};
use zelazo_ir::Code;
use zelazo_test::Harness;
use zelazo_widgets::*;

const LONG: usize = 600;

type Build = Box<dyn Fn(&ViewCx, &str) -> Element<()> + Send + Sync>;

struct Page {
    build: Build,
    text: String,
}

impl App for Page {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        column(cx, "page", Space::Md, [(self.build)(cx, &self.text)])
    }
}

fn texts() -> [String; 6] {
    [
        String::new(),
        "x".repeat(LONG),
        "word ".repeat(LONG / 5),
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} abc \u{5e2}\u{5d5}\u{5dc}\u{5dd}".to_owned(),
        "e\u{301}\u{301}\u{301} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{202e}abc".to_owned(),
        "a\nb\r\n\tc\0d".to_owned(),
    ]
}

fn widgets() -> Vec<(&'static str, Build)> {
    let none = Vec::<String>::new;
    let mut all: Vec<(&'static str, Build)> = vec![
        ("badge", Box::new(|cx, text| badge(cx, "w", text, BadgeKind::default()))),
        (
            "count",
            Box::new(|cx, text| with_count(cx, "w", label("l", text), u32::MAX, text)),
        ),
        (
            "segmented",
            Box::new(|cx, text| segmented(cx, "w", text, [text, "b", text], 9).on_select(|_| ())),
        ),
        (
            "segmented none",
            Box::new(move |cx, text| segmented(cx, "w", text, none(), 0).on_select(|_| ())),
        ),
        (
            "breadcrumb",
            Box::new(|cx, text| breadcrumb(cx, "w", text, [text, text, "c"], |_| ())),
        ),
        (
            "breadcrumb none",
            Box::new(move |cx, text| breadcrumb(cx, "w", text, none(), |_| ())),
        ),
        (
            "stepper",
            Box::new(|cx, text| stepper(cx, "w", text, [text, text, "c"], usize::MAX, |_| ())),
        ),
        (
            "stepper none",
            Box::new(move |cx, text| stepper(cx, "w", text, none(), 0, |_| ())),
        ),
        (
            "pagination",
            Box::new(|cx, text| pagination(cx, "w", text, (usize::MAX, usize::MAX), |_| ())),
        ),
        (
            "pagination none",
            Box::new(|cx, text| pagination(cx, "w", text, (0, 3), |_| ())),
        ),
        ("avatar", Box::new(|cx, text| avatar(cx, "w", text, 0.0, None))),
        ("avatar large", Box::new(|cx, text| avatar(cx, "w", text, 400.0, None))),
        ("banner", Box::new(|cx, text| banner(cx, "w", BadgeKind::Info, text))),
        (
            "status page",
            Box::new(|cx, text| status_page(cx, "w", None, text, text)),
        ),
        (
            "tabs",
            Box::new(|cx, text| tabs(cx, "w", [text, "b"], 7).on_select(label("body", "b"), |_| ())),
        ),
        (
            "collapsing",
            Box::new(|cx, text| collapsing(cx, "w", text, true, (), || label("l", text))),
        ),
        (
            "key caps",
            Box::new(|cx, text| {
                let key = text.chars().next().map_or(Key::Space, Key::Char);
                key_caps(cx, "w", KeyChord::new(key, Modifiers::CTRL))
            }),
        ),
        (
            "tooltip",
            Box::new(|cx, text| with_tooltip(cx, "w", label("w", "l"), text)),
        ),
        (
            "drag value",
            Box::new(|cx, text| {
                let spec = NumberSpec::new(f64::NAN..=f64::NAN).prefix(text).suffix(text);
                drag_value(cx, "w", text, &NumberState::new(f64::NAN), &spec).build(|_| ())
            }),
        ),
        (
            "field",
            Box::new(|cx, text| {
                input_group(cx, text_input(cx, "w", text, text).build().on_input(|_| ()))
                    .prefix(text)
                    .suffix(text)
                    .clear_button("Clear", ())
                    .build()
            }),
        ),
        (
            "combo box",
            Box::new(|cx, text| {
                let options = ComboOptions::new([text, "b", ""]);
                let mut state = ComboState::new(text);
                state.apply(ComboInput::Toggle, &options);
                combo_box(cx, "w", text, &options, &state).build(|_| ())
            }),
        ),
        (
            "combo box none",
            Box::new(move |cx, text| {
                let options = ComboOptions::new(none()).only_options();
                let mut state = ComboState::new(text);
                state.apply(ComboInput::Toggle, &options);
                state.apply(ComboInput::Move(ComboMove::Next), &options);
                combo_box(cx, "w", text, &options, &state)
                    .no_matches(text)
                    .build(|_| ())
            }),
        ),
        (
            "reorder",
            Box::new(|cx, text| {
                let rows = [ReorderRow {
                    id: text.to_owned(),
                    name: text.to_owned(),
                    content: label("content", text),
                }];
                reorder_list(cx, "w", text, 0.0, rows, &ReorderState::default(), |_| ())
            }),
        ),
        (
            "palette",
            Box::new(|cx, text| {
                let mut state = PaletteState::default();
                state.open();
                let commands = [Command::new(text).group(text), Command::new("")];
                let palette = command_palette(cx, "w", &state, &commands, |_| ());
                Element::container("over").with_children(palette)
            }),
        ),
        (
            "shortcut list",
            Box::new(|cx, text| {
                let chord = KeyChord::new(Key::Escape, Modifiers::NONE);
                let commands = [Command::new(text).group(text), Command::new("")].map(|command| command.chord(chord));
                shortcut_list(cx, "w", text, &commands)
            }),
        ),
        (
            "completion",
            Box::new(|cx, text| {
                let query = CompletionQuery {
                    field: "w".to_owned(),
                    word: text.to_owned(),
                    line: 0,
                    range: 0..text.chars().count(),
                    typed: true,
                };
                let suggest = |_: &CompletionQuery| vec![Suggestion::new(text).note(text), Suggestion::new("")];
                let field = |list| text_input(cx, "w", "n", text).build_with_popup(list).on_input(|_| ());
                cx.focus_on_show("w");
                with_completion(
                    cx,
                    "w",
                    &CompletionState::default(),
                    Some(query),
                    suggest,
                    field,
                    |_| (),
                )
            }),
        ),
    ];
    for (name, values) in [
        ("pie none", vec![]),
        ("pie nothing", vec![0.0, -1.0, f64::NAN]),
        ("pie huge", vec![f64::MAX, f64::MAX, f64::INFINITY]),
        ("pie many", vec![1.0; 500]),
    ] {
        all.push((
            name,
            Box::new(move |cx, text| {
                let slices: Vec<Slice> = values.iter().map(|value| Slice::new(text, *value, "#ff0000")).collect();
                let size = if text.is_empty() { 0.0 } else { 120.0 };
                pie_chart(cx, "w", text, &slices, size, 0.6)
            }),
        ));
    }
    for (name, points) in [
        ("line none", vec![]),
        ("line nothing", vec![(f64::NAN, 1.0), (1.0, f64::INFINITY)]),
        ("line one", vec![(1.7e18, 1.7e18)]),
        ("line huge", vec![(f64::MIN, f64::MAX), (f64::MAX, f64::MIN)]),
    ] {
        let bars: Vec<Bar> = points.iter().map(|point| Bar::new("", point.1)).collect();
        all.push((
            name,
            Box::new(move |cx, text| {
                let series = [Series::new(text, "#ff0000", points.clone()).area()];
                line_chart(cx, "w", text, &series, 300.0, 200.0).build()
            }),
        ));
        all.push((
            name,
            Box::new(move |cx, text| bar_chart(cx, "w", text, &bars, "#ff0000", 300.0, 200.0)),
        ));
    }
    for (name, range) in [
        ("slider no range", f64::INFINITY..=f64::NEG_INFINITY),
        ("slider huge range", f64::MIN..=f64::MAX),
    ] {
        let both = range.clone();
        all.push((
            name,
            Box::new(move |_, text| {
                slider("w", text, f64::NAN, range.clone())
                    .ticks(0.1)
                    .width(0.0)
                    .on_change(|_| ())
            }),
        ));
        all.push((
            name,
            Box::new(move |cx, text| {
                let state = RangeState::new(f64::NAN, f64::INFINITY);
                range_slider(cx, "w", text, &state, both.clone()).build(|_| ())
            }),
        ));
    }
    all
}

/// What such data is told about; anything else would be a fault of the widget.
const EXPECTED: [Code; 5] = [
    Code::MissingGlyph,
    Code::MissingName,
    Code::ContentOverflows,
    Code::InvalidKey,
    Code::NonFiniteNumber,
];

#[test]
fn odd_data_in_odd_windows_draws_and_takes_keys_and_every_box_is_finite() {
    let keys = [
        Key::Tab,
        Key::Down,
        Key::Right,
        Key::Enter,
        Key::End,
        Key::Char('a'),
        Key::Escape,
    ];
    for index in 0..widgets().len() {
        for (at, text) in texts().into_iter().enumerate() {
            for (size, scale) in [((60, 40), 3.0), ((320, 200), 1.25)] {
                let (name, build) = widgets().swap_remove(index);
                let page = Page {
                    build,
                    text: text.clone(),
                };
                let mut h = EXPECTED
                    .into_iter()
                    .fold(Harness::new(page).size(size.0, size.1).scale(scale), Harness::allow);
                let tree = h.tree().unwrap();
                let finite = tree.nodes.iter().all(|node| {
                    let rect = node.rect;
                    [rect.x, rect.y, rect.width, rect.height]
                        .iter()
                        .all(|side| side.is_finite())
                });
                assert!(finite, "{name} with text {at} in {size:?}");
                h.frame().unwrap();
                for key in keys {
                    h.key(key).unwrap();
                }
                h.assert_clean();
            }
        }
    }
}

#[test]
fn a_theme_without_the_optional_veil_draws_every_widget() {
    let without_veil: String = include_str!("../../../zelazo-theme/themes/dark.toml")
        .lines()
        .filter(|line| !line.starts_with("ghost"))
        .flat_map(|line| [line, "\n"])
        .collect();
    for index in 0..widgets().len() {
        let (name, build) = widgets().swap_remove(index);
        let page = Page {
            build,
            text: "text".to_owned(),
        };
        let theme = zelazo_theme::load(&without_veil).unwrap().theme;
        let mut h = Harness::new(page).theme(theme).size(640, 480);
        let unknown: Vec<_> = h
            .tree()
            .unwrap()
            .diagnostics
            .into_iter()
            .filter(|found| found.code == Code::UnknownToken)
            .collect();
        assert!(unknown.is_empty(), "{name}: {unknown:?}");
    }
}
