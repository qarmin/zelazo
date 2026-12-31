//! Every control beside itself in each state a pointer or the application can put it in, so one picture per theme
//! shows a state nobody would otherwise look at. Nothing here changes: the page is a picture of states.

use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Align, CheckState, Dimension, LayoutStyle, Shown, Size};
use zelazo_theme::Color;
use zelazo_widgets::{
    ButtonKind, ColorPickerState, ComboOptions, ComboState, Date, DropdownState, ElementExt, NumberInput, NumberSpec,
    NumberState, RangeState, SpinBoxState, TableColumn, TreeRow, button, checkbox, color_picker, column, combo_box,
    date_picker, drag_value, dropdown, muted, radio, range_slider, row, slider, spin_box, switch, table, tabs,
    text_area, text_input, tree_view,
};

use crate::Msg;

const NAME_WIDTH: f32 = 124.0;
const CELL_WIDTH: f32 = 104.0;

fn cell_width(cx: &ViewCx) -> f32 {
    cx.beside_text(CELL_WIDTH)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Rest,
    Hovered,
    Pressed,
    Focused,
    Disabled,
    /// A value the application does not accept.
    Invalid,
}

impl State {
    const ALL: [Self; 6] = [
        Self::Rest,
        Self::Hovered,
        Self::Pressed,
        Self::Focused,
        Self::Disabled,
        Self::Invalid,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Rest => "rest",
            Self::Hovered => "hovered",
            Self::Pressed => "pressed",
            Self::Focused => "focused",
            Self::Disabled => "disabled",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Clone, Copy)]
enum Control {
    Button(ButtonKind),
    Checkbox(CheckState),
    Switch(bool),
    Radio(bool),
    Spin,
    Number,
    Slider,
    Field(&'static str),
    Area(&'static str),
    Dropdown,
    Combo,
    Range,
    Tabs,
    ClosableTabs,
    Table,
    Tree,
}

impl Control {
    /// Whether the widget can show a value as not accepted.
    const fn has_invalid(self) -> bool {
        matches!(
            self,
            Self::Field(_) | Self::Area(_) | Self::Combo | Self::Spin | Self::Number
        )
    }
}

type Row = (&'static str, &'static str, Control);

const ROWS: [Row; 16] = [
    ("primary", "Primary button", Control::Button(ButtonKind::Primary)),
    ("secondary", "Secondary button", Control::Button(ButtonKind::Secondary)),
    ("ghost", "Ghost button", Control::Button(ButtonKind::Ghost)),
    ("danger", "Danger button", Control::Button(ButtonKind::Danger)),
    ("unchecked", "Checkbox", Control::Checkbox(CheckState::Off)),
    ("checked", "Checkbox, on", Control::Checkbox(CheckState::On)),
    ("mixed", "Checkbox, mixed", Control::Checkbox(CheckState::Mixed)),
    ("off", "Switch", Control::Switch(false)),
    ("on", "Switch, on", Control::Switch(true)),
    ("radio", "Radio button", Control::Radio(false)),
    ("radio-on", "Radio button, on", Control::Radio(true)),
    ("spin", "Spin box", Control::Spin),
    ("number", "Drag value", Control::Number),
    ("slider", "Slider", Control::Slider),
    ("filled", "Text field", Control::Field("Ada")),
    ("empty", "Text field, empty", Control::Field("")),
];

const MORE_ROWS: [Row; 9] = [
    ("area", "Text area", Control::Area("Two lines\nof text")),
    ("area-empty", "Text area, empty", Control::Area("")),
    ("dropdown", "Dropdown", Control::Dropdown),
    ("combo", "Combo box", Control::Combo),
    ("range", "Range slider", Control::Range),
    ("tabs", "Tabs", Control::Tabs),
    ("closable-tabs", "Closable tab", Control::ClosableTabs),
    ("table", "Table, row 2 selected", Control::Table),
    ("tree", "Tree, row 2 selected", Control::Tree),
];

fn cell(key: String, width: f32, content: Element<Msg>) -> Element<Msg> {
    Element::container(key)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(width),
                height: Dimension::Auto,
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(content)
}

fn control(cx: &ViewCx, key: &str, control: Control, state: State) -> Element<Msg> {
    let (disabled, invalid) = (state == State::Disabled, state == State::Invalid);
    if invalid && !control.has_invalid() {
        return muted(&format!("{key}-none"), "no such state");
    }
    let element = match control {
        Control::Button(kind) => button(cx, key, "Button")
            .kind(kind)
            .disabled(disabled)
            .on_press(Msg::Shown),
        Control::Checkbox(checked) => checkbox(cx, key, "Option", checked)
            .disabled(disabled)
            .on_toggle(|_| Msg::Shown),
        Control::Switch(on) => switch(cx, key, "Option", on)
            .disabled(disabled)
            .on_toggle(|_| Msg::Shown),
        Control::Radio(selected) => radio(cx, key, "Option", selected)
            .disabled(disabled)
            .on_select(Msg::Shown),
        Control::Spin => {
            // Out of the range 0 to 10: a draft the spin box does not take.
            let state = SpinBoxState {
                value: 3,
                text: if invalid { "30" } else { "3" }.to_owned(),
            };
            spin_box(cx, key, "Count", &state, 0..=10)
                .field_width(cell_width(cx) - 2.0 * (cx.controls().height + cx.space(Space::Xs)))
                .disabled(disabled)
                .build(|_| Msg::Shown)
        }
        Control::Number => {
            let spec = NumberSpec::new(0.0..=10.0).step(0.5).suffix(" mm");
            let mut state = NumberState::new(2.5);
            if invalid {
                state.apply(NumberInput::Edit, &spec);
                state.apply(NumberInput::Text("2.5.".to_owned()), &spec);
            }
            drag_value(cx, key, "Width", &state, &spec)
                .disabled(disabled)
                .build(|_| Msg::Shown)
        }
        Control::Slider => slider(key, "Level", 40.0, 0.0..=100.0)
            .width(cell_width(cx) - 24.0)
            .disabled(disabled)
            .on_change(|_| Msg::Shown),
        Control::Field(text) => text_input(cx, key, "Name", text)
            .width_chars(FIELD_CHARS)
            .placeholder("type here")
            .disabled(disabled)
            .invalid(invalid)
            .build()
            .on_input(|_| Msg::Shown),
        Control::Area(text) => text_area(cx, key, "Notes", text)
            .placeholder("type here")
            .disabled(disabled)
            .invalid(invalid)
            .build()
            .on_input(|_| Msg::Shown),
        Control::Dropdown => {
            let chosen = DropdownState {
                selected: Some(1),
                disabled,
                ..DropdownState::default()
            };
            dropdown(
                cx,
                key,
                "Size",
                &["Small", "Medium", "Large"],
                &chosen,
                cell_width(cx) - 8.0,
                |_| Msg::Shown,
            )
        }
        Control::Combo => combo_box(
            cx,
            key,
            "Size",
            &ComboOptions::new(["Medium"]),
            &ComboState::new("Medium"),
        )
        .width_chars(FIELD_CHARS - 1)
        .disabled(disabled)
        .invalid(invalid)
        .build(|_| Msg::Shown),
        Control::Range => range_slider(cx, key, "Range", &RangeState::new(20.0, 60.0), 0.0..=100.0)
            .width(cell_width(cx) - 24.0)
            .disabled(disabled)
            .build(|_| Msg::Shown),
        Control::Tabs => tabs(cx, key, ["A", "B"], 0)
            .disabled(disabled)
            .on_select(Element::container(format!("{key}-content")), |_| Msg::Shown),
        Control::ClosableTabs => tabs(cx, key, ["A"], 0)
            .disabled(disabled)
            .closable_bar(|_| Msg::Shown, |_| Msg::Shown),
        Control::Table => {
            let columns = [TableColumn::new("name", "Name", cell_width(cx) - 10.0)];
            let height = cx.controls().table_header + 2.0 * cx.controls().table_row + 2.0;
            table(cx, key, "Table", &columns, 2, height)
                .selected(Some(1))
                .disabled(disabled)
                .build(
                    |row, _| if row == 0 { "Earth" } else { "Mars" }.to_owned(),
                    |_| Msg::Shown,
                )
        }
        Control::Tree => {
            let rows =
                [("folder", "Folder", 0, true), ("file", "File", 1, false)].map(|(id, label, depth, parent)| TreeRow {
                    id: id.to_owned(),
                    label: label.to_owned(),
                    depth,
                    has_children: parent,
                    expanded: parent,
                });
            tree_view(cx, key, "Tree", &rows)
                .height(2.0 * cx.controls().tree_row + 2.0)
                .selected(Some(1))
                .disabled(disabled)
                .build(|_| Msg::Shown)
        }
    };
    match state {
        State::Rest | State::Disabled | State::Invalid => element,
        State::Hovered => element.shown_as(Shown::Hovered),
        State::Pressed => element.shown_as(Shown::Pressed),
        State::Focused => element.shown_as(Shown::Focused),
    }
}

/// A field in a cell of the grid is this many characters wide, so it fits the cell.
const FIELD_CHARS: u32 = 8;

/// The States page: buttons, toggles, radio buttons, the slider and text fields.
pub fn page(cx: &ViewCx) -> Vec<Element<Msg>> {
    states_table(cx, &ROWS, Space::Sm)
}

/// The More states page: the text area, the dropdown, the combo box, the range slider, tabs (also with a close button), a table and a tree, which do not fit under the rest.
pub fn more(cx: &ViewCx) -> Vec<Element<Msg>> {
    states_table(cx, &MORE_ROWS, Space::Xs)
}

fn states_table(cx: &ViewCx, rows: &[Row], gap: Space) -> Vec<Element<Msg>> {
    let heads = State::ALL.into_iter().map(|state| {
        cell(
            format!("state-{}", state.name()),
            cell_width(cx),
            muted(&format!("state-{}-name", state.name()), state.name()),
        )
    });
    let header = std::iter::once(cell(
        "state-corner".to_owned(),
        cx.beside_text(NAME_WIDTH),
        muted("state-corner-name", ""),
    ));
    let rows = rows.iter().map(|&(id, name, kind)| {
        let cells = State::ALL.into_iter().map(|state| {
            let key = format!("{id}-{}", state.name());
            cell(format!("{key}-cell"), cell_width(cx), control(cx, &key, kind, state))
        });
        let name = cell(
            format!("{id}-row-name"),
            cx.beside_text(NAME_WIDTH),
            muted(&format!("{id}-name"), name),
        );
        row(cx, &format!("{id}-row"), Space::Sm, std::iter::once(name).chain(cells))
    });
    let head = row(cx, "state-heads", Space::Sm, header.chain(heads));
    vec![column(cx, "states", gap, std::iter::once(head).chain(rows))]
}

/// The Disabled pickers page: the date and color pickers, too large for a cell of the states table; the Pickers page
/// shows them enabled.
pub fn disabled_pickers(cx: &ViewCx) -> Vec<Element<Msg>> {
    let day = Date::new(2026, 11, 13);
    let date = day.map_or_else(
        || muted("date-off-none", "no such day"),
        |day| {
            date_picker(cx, "date-off", "Date, disabled", day)
                .selected(Some(day))
                .today(day)
                .disabled(true)
                .build(|_| Msg::Shown)
        },
    );
    let color = ColorPickerState {
        disabled: true,
        ..ColorPickerState::new(Color::rgb(0, 229, 255))
    };
    vec![
        row(
            cx,
            "disabled-pickers",
            Space::Lg,
            [
                date,
                color_picker(cx, "color-off", "Color, disabled", &color, |_| Msg::Shown),
            ],
        )
        .layout(LayoutStyle {
            gap: cx.space(Space::Lg),
            align_items: Align::Start,
            wrap: true,
            ..LayoutStyle::default()
        }),
    ]
}
