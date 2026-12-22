use zelazo_app::{Element, Space, ViewCx};
use zelazo_ir::{Dimension, Effects, LayoutStyle, Size, Style};
use zelazo_theme::Color;
use zelazo_widgets::{
    ColorInput, ColorPickerState, DropdownInput, DropdownState, ElementExt, NumberInput, NumberSpec, NumberState, Span,
    button, checkbox, color_picker, column, drag_value, dropdown, label, link, muted, progress_bar, radio_group,
    rich_text, row_wrap, separator, slider, spinner, text_input, with_tooltip,
};

const CHOICES: [&str; 3] = ["First", "Second", "Third"];
const DEGREES: std::ops::RangeInclusive<f64> = 0.0..=360.0;
const NAME_WIDTH: f32 = 130.0;
const PROGRESS_WIDTH: f32 = 220.0;
const PROGRESS_HEIGHT: f32 = 8.0;
const OPACITY_PERCENT: u8 = 100;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Text(String),
    Boolean(bool),
    Toggle,
    Radio(usize),
    Choice(DropdownInput),
    Scalar(f64),
    Number(NumberInput),
    RangeLow(f64),
    RangeHigh(f64),
    Color(ColorInput),
    Visible(bool),
    Enabled(bool),
    Opacity(f64),
    Collapsed(bool),
}

pub struct State {
    enabled: bool,
    visible: bool,
    boolean: bool,
    opacity: f64,
    radio: usize,
    choice: DropdownState,
    scalar: NumberState,
    range: (f64, f64),
    text: String,
    color: ColorPickerState,
    expanded: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            enabled: true,
            visible: true,
            boolean: false,
            opacity: 1.0,
            radio: 0,
            choice: DropdownState {
                selected: Some(0),
                ..DropdownState::default()
            },
            scalar: NumberState::new(42.0),
            range: (90.0, 250.0),
            text: String::new(),
            color: ColorPickerState::new(Color::rgb(173, 216, 230)),
            expanded: false,
        }
    }
}

fn degrees() -> NumberSpec {
    NumberSpec::new(DEGREES).speed(1.0)
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Text(text) => self.text = text,
            Msg::Boolean(on) => self.boolean = on,
            Msg::Toggle => self.boolean = !self.boolean,
            Msg::Radio(index) => {
                self.radio = index;
                self.choice.selected = Some(index);
            }
            Msg::Choice(input) => {
                if let Some(index) = self.choice.apply(input) {
                    self.radio = index;
                }
            }
            Msg::Scalar(value) => self.scalar.value = value,
            Msg::Number(input) => drop(self.scalar.apply(input, &degrees())),
            Msg::RangeLow(value) => self.range.0 = value.min(self.range.1),
            Msg::RangeHigh(value) => self.range.1 = value.max(self.range.0),
            Msg::Color(input) => drop(self.color.apply(input)),
            Msg::Visible(visible) => self.visible = visible,
            Msg::Enabled(enabled) => self.enabled = enabled,
            Msg::Opacity(opacity) => self.opacity = opacity.clamp(0.0, 1.0),
            Msg::Collapsed(expanded) => self.expanded = expanded,
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let enabled = self.enabled;
        let choices = CHOICES.map(String::from);
        let rows: Vec<(&str, Element<Msg>)> = vec![
            ("Label", label("wg-label-text", "Welcome to the widget gallery!")),
            (
                "Hyperlink",
                rich_text(cx, "wg-hyper", &[Span::code("zelazo on GitHub")]),
            ),
            (
                "TextEdit",
                text_input(cx, "wg-text", "Write something here", self.text.clone())
                    .placeholder("Write something here")
                    .disabled(!enabled)
                    .build()
                    .on_input(Msg::Text),
            ),
            (
                "Button",
                button(cx, "wg-button", "Click me!")
                    .disabled(!enabled)
                    .on_press(Msg::Toggle),
            ),
            ("Link", link("wg-link", "Click me!", Msg::Toggle)),
            (
                "Checkbox",
                checkbox(cx, "wg-check", "Checkbox", self.boolean)
                    .disabled(!enabled)
                    .on_toggle(Msg::Boolean),
            ),
            (
                "RadioButton",
                radio_group(cx, "wg-radio", "RadioButton", CHOICES, Some(self.radio))
                    .horizontal()
                    .disabled(!enabled)
                    .on_select(Msg::Radio),
            ),
            (
                "ComboBox",
                dropdown(
                    cx,
                    "wg-combo",
                    "Take your pick",
                    &choices,
                    self.choice,
                    160.0,
                    Msg::Choice,
                ),
            ),
            (
                "Slider",
                row_wrap(
                    cx,
                    "wg-slider-row",
                    Space::Sm,
                    [
                        slider("wg-slider", "Slider", self.scalar.value, DEGREES)
                            .disabled(!enabled)
                            .on_change(Msg::Scalar),
                        muted("wg-slider-value", format!("{:.0}\u{b0}", self.scalar.value)),
                    ],
                ),
            ),
            (
                "DragValue",
                drag_value(cx, "wg-number", "DragValue", &self.scalar, &degrees())
                    .disabled(!enabled)
                    .build(Msg::Number),
            ),
            (
                "RangeSlider",
                row_wrap(
                    cx,
                    "wg-range-row",
                    Space::Sm,
                    [
                        slider("wg-range-low", "Range start", self.range.0, DEGREES)
                            .width(120.0)
                            .disabled(!enabled)
                            .on_change(Msg::RangeLow),
                        slider("wg-range-high", "Range end", self.range.1, DEGREES)
                            .width(120.0)
                            .disabled(!enabled)
                            .on_change(Msg::RangeHigh),
                    ],
                ),
            ),
            (
                "ProgressBar",
                progress_bar("wg-progress", "Progress", (self.scalar.value / 360.0) as f32).layout(LayoutStyle {
                    size: Size {
                        width: Dimension::Px(PROGRESS_WIDTH),
                        height: Dimension::Px(PROGRESS_HEIGHT),
                    },
                    ..LayoutStyle::default()
                }),
            ),
            (
                "Color picker",
                color_picker(cx, "wg-color", "Color", &self.color, Msg::Color),
            ),
            ("Separator", separator("wg-separator")),
            (
                "CollapsingHeader",
                column(
                    cx,
                    "wg-collapse",
                    Space::Sm,
                    [
                        checkbox(cx, "wg-collapse-toggle", "Click to see what is hidden!", self.expanded)
                            .on_toggle(Msg::Collapsed),
                    ]
                    .into_iter()
                    .chain(self.expanded.then(|| {
                        row_wrap(
                            cx,
                            "wg-collapse-body",
                            Space::Sm,
                            [
                                muted("wg-collapse-text", "It's a Spinner"),
                                spinner("wg-spinner", "Spinner", 18.0),
                            ],
                        )
                    })),
                ),
            ),
        ];
        let lines = rows.into_iter().enumerate().map(|(index, (name, widget))| {
            let name = muted(&format!("wg-name-{index}"), name).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(NAME_WIDTH),
                    height: Dimension::Auto,
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            });
            row_wrap(cx, &format!("wg-line-{index}"), Space::Md, [name, widget])
        });
        let table = column(cx, "wg-grid", Space::Sm, lines);
        let opacity = if self.visible {
            (self.opacity * f64::from(OPACITY_PERCENT)).round() as u8
        } else {
            0
        };
        let table = table.style(Style {
            effects: Effects {
                opacity: Some(opacity),
                ..Effects::default()
            }
            .into(),
            ..Style::default()
        });
        column(
            cx,
            "wg",
            Space::Md,
            [
                table,
                separator("wg-rule"),
                row_wrap(
                    cx,
                    "wg-options",
                    Space::Md,
                    [
                        with_tooltip(
                            cx,
                            "wg-visible-tip",
                            checkbox(cx, "wg-visible", "Visible", self.visible).on_toggle(Msg::Visible),
                            "Uncheck to hide all the widgets.",
                        ),
                        checkbox(cx, "wg-enabled", "Interactive", self.enabled)
                            .disabled(!self.visible)
                            .on_toggle(Msg::Enabled),
                        slider("wg-opacity", "Opacity", self.opacity, 0.0..=1.0)
                            .step(0.01)
                            .width(120.0)
                            .on_change(Msg::Opacity),
                        muted("wg-opacity-label", "Opacity"),
                    ],
                ),
            ],
        )
    }
}
