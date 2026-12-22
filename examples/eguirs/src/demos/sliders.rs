use std::ops::RangeInclusive;

use zelazo_app::{Element, Space, ViewCx};
use zelazo_widgets::{
    NumberInput, NumberSpec, NumberState, SpinBoxState, SpinInput, button, checkbox, column, drag_value, label, muted,
    radio_group, row_wrap, separator, slider, spin_box,
};

const TYPES: [&str; 2] = ["i32", "f64"];
const STEP_RANGE: RangeInclusive<i64> = 1..=1000;
const DEFAULT_MAX: f64 = 10_000.0;
const DEFAULT_VALUE: f64 = 10.0;
const DEFAULT_STEP: i64 = 10;
const FLOAT_DECIMALS: usize = 2;
const EDGE_LIMIT: f64 = 100_000.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Value(f64),
    Number(NumberInput),
    Min(f64),
    Max(f64),
    Pi,
    TrailingFill(bool),
    UseSteps(bool),
    Step(SpinInput),
    Type(usize),
    Reset,
}

pub struct State {
    min: f64,
    max: f64,
    value: NumberState,
    trailing_fill: bool,
    use_steps: bool,
    step: SpinBoxState,
    integer: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            min: 0.0,
            max: DEFAULT_MAX,
            value: NumberState::new(DEFAULT_VALUE),
            trailing_fill: false,
            use_steps: false,
            step: SpinBoxState::new(DEFAULT_STEP),
            integer: false,
        }
    }
}

impl State {
    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Value(value) => self.value.value = if self.integer { value.round() } else { value },
            Msg::Number(input) => {
                let spec = self.spec();
                self.value.apply(input, &spec);
            }
            Msg::Min(min) => self.min = min.min(self.max),
            Msg::Max(max) => self.max = max.max(self.min),
            Msg::Pi => self.value.value = std::f64::consts::PI.clamp(self.min, self.max),
            Msg::TrailingFill(on) => self.trailing_fill = on,
            Msg::UseSteps(on) => self.use_steps = on,
            Msg::Step(input) => drop(self.step.apply(input, &STEP_RANGE, 1)),
            Msg::Type(index) => {
                self.integer = index == 0;
                if self.integer {
                    self.value.value = self.value.value.round();
                }
            }
            Msg::Reset => *self = Self::default(),
        }
    }

    /// What the number beside the slider takes: the slider's own range.
    fn spec(&self) -> NumberSpec {
        let spec = NumberSpec::new(self.min..=self.max);
        if self.integer {
            spec
        } else {
            spec.decimals(FLOAT_DECIMALS)
        }
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let step = if self.use_steps {
            self.step.value as f64
        } else if self.integer {
            1.0
        } else {
            0.0
        };
        let name = if self.integer {
            "i32 demo slider"
        } else {
            "f64 demo slider"
        };
        let mut shown = vec![row_wrap(
            cx,
            "sl-main",
            Space::Sm,
            [
                slider("sl-value", name, self.value.value, self.min..=self.max)
                    .step(step.max(f64::EPSILON))
                    .width(260.0)
                    .on_change(Msg::Value),
                drag_value(cx, "sl-number", name, &self.value, &self.spec()).build(Msg::Number),
            ],
        )];
        if !self.integer {
            shown.push(muted(
                "sl-decimals",
                "Sliders will intelligently pick how many decimals to show. You can always see the full precision value by hovering the value.",
            ));
            shown.push(button(cx, "sl-pi", "Assign PI").on_press(Msg::Pi));
        }
        shown.extend([
            separator("sl-rule-1"),
            label("sl-range", "Slider range:"),
            row_wrap(
                cx,
                "sl-left-row",
                Space::Sm,
                [
                    slider("sl-left", "left", self.min, -EDGE_LIMIT..=EDGE_LIMIT)
                        .width(260.0)
                        .on_change(Msg::Min),
                    muted("sl-left-text", "left"),
                ],
            ),
            row_wrap(
                cx,
                "sl-right-row",
                Space::Sm,
                [
                    slider("sl-right", "right", self.max, -EDGE_LIMIT..=EDGE_LIMIT)
                        .width(260.0)
                        .on_change(Msg::Max),
                    muted("sl-right-text", "right"),
                ],
            ),
            separator("sl-rule-2"),
            checkbox(cx, "sl-trailing", "Toggle trailing color", self.trailing_fill).on_toggle(Msg::TrailingFill),
            muted(
                "sl-trailing-note",
                "When enabled, trailing color will be painted up until the handle.",
            ),
            separator("sl-rule-3"),
            checkbox(cx, "sl-steps", "Use steps", self.use_steps).on_toggle(Msg::UseSteps),
            muted(
                "sl-steps-note",
                "When enabled, the minimal value change would be restricted to a given step.",
            ),
        ]);
        if self.use_steps {
            shown.push(spin_box(cx, "sl-step", "Step", &self.step, STEP_RANGE).build(Msg::Step));
        }
        shown.extend([
            separator("sl-rule-4"),
            row_wrap(
                cx,
                "sl-type",
                Space::Md,
                [
                    label("sl-type-label", "Slider type:"),
                    radio_group(
                        cx,
                        "sl-type-radio",
                        "Slider type",
                        TYPES,
                        Some(usize::from(!self.integer)),
                    )
                    .horizontal()
                    .on_select(Msg::Type),
                ],
            ),
            button(cx, "sl-reset", "Reset").on_press(Msg::Reset),
        ]);
        column(
            cx,
            "sliders",
            Space::Sm,
            [label(
                "sl-hint",
                "You can click a slider value to edit it with the keyboard.",
            )],
        )
        .with_children(shown)
    }
}
