//! The `[color]` table resolved to colors: literals, `@color.x` aliases, and colors derived in OKLCH by
//! `lighter(c, n)`, `darker(c, n)`, `mix(a, b, n)`, `hover(c)`, `pressed(c)`, `weaker(c)` and `stronger(c)`; the
//! seeds a theme lists in `shades` get their `-hover`, `-pressed`, `_weak` and `_strong` colors derived this way.

use std::collections::{BTreeMap, HashSet};

use zelazo_ir::{Code, DataValue, Diagnostic, Diagnostics};

use crate::color::{Color, ColorError};
use crate::file::Scheme;
use crate::oklch::{lighter, lightness, mix};

pub(crate) enum ColorFailure {
    Invalid(ColorError),
    Cycle(Vec<String>),
    UnknownAlias(String),
    Expression(String),
}

const FUNCTIONS: [&str; 7] = ["lighter", "darker", "mix", "hover", "pressed", "weaker", "stronger"];

/// Above this lightness a color is near white: its hover darkens it instead of lightening it.
const NEAR_WHITE: f32 = 0.8;

pub(crate) fn resolve_colors(
    raw: &BTreeMap<String, String>,
    shades: &[String],
    scheme: Scheme,
    found: &mut Diagnostics,
) -> BTreeMap<String, Color> {
    let mut raw = raw.clone();
    for seed in shades {
        for (suffix, function) in [
            ("-hover", "hover"),
            ("-pressed", "pressed"),
            ("_weak", "weaker"),
            ("_strong", "stronger"),
        ] {
            raw.insert(format!("{seed}{suffix}"), format!("{function}(@color.{seed})"));
        }
    }
    let mut resolver = Resolver {
        raw: &raw,
        scheme,
        done: BTreeMap::new(),
        visiting: Vec::new(),
    };
    let mut reported_cycles: HashSet<Vec<String>> = HashSet::new();
    for name in raw.keys() {
        match resolver.token(name) {
            Ok(_) => {}
            Err(ColorFailure::Cycle(mut members)) => {
                members.sort();
                members.dedup();
                if reported_cycles.insert(members.clone()) {
                    found.push(cycle_diagnostic(&members));
                }
            }
            Err(failure) => found.push(color_diagnostic(name, &failure)),
        }
    }
    resolver.done
}

struct Resolver<'a> {
    raw: &'a BTreeMap<String, String>,
    scheme: Scheme,
    done: BTreeMap<String, Color>,
    visiting: Vec<String>,
}

impl Resolver<'_> {
    fn token(&mut self, name: &str) -> Result<Color, ColorFailure> {
        if let Some(color) = self.done.get(name) {
            return Ok(*color);
        }
        if let Some(at) = self.visiting.iter().position(|seen| seen == name) {
            let mut cycle = self.visiting.split_off(at);
            cycle.push(name.to_owned());
            return Err(ColorFailure::Cycle(cycle));
        }
        let text = self
            .raw
            .get(name)
            .ok_or_else(|| ColorFailure::UnknownAlias(format!("color.{name}")))?;
        self.visiting.push(name.to_owned());
        let value = self.value(text);
        self.visiting.retain(|seen| seen != name);
        let color = value?;
        self.done.insert(name.to_owned(), color);
        Ok(color)
    }

    fn value(&mut self, text: &str) -> Result<Color, ColorFailure> {
        let text = text.trim();
        if let Some(alias) = text.strip_prefix('@') {
            let target = alias
                .strip_prefix("color.")
                .ok_or_else(|| ColorFailure::UnknownAlias(alias.to_owned()))?;
            return self.token(target);
        }
        match call(text) {
            Some((function, arguments)) => self.derived(function, &arguments),
            None => Color::parse(text).map_err(ColorFailure::Invalid),
        }
    }

    fn derived(&mut self, function: &str, arguments: &[&str]) -> Result<Color, ColorFailure> {
        if !FUNCTIONS.contains(&function) {
            return Err(ColorFailure::Expression(format!(
                "{function} is not a color function: {}",
                FUNCTIONS.join(", ")
            )));
        }
        let wrong = || {
            ColorFailure::Expression(format!(
                "{function} takes {}",
                match function {
                    "lighter" | "darker" => "a color and a number of lightness points: lighter(@color.accent, 5)",
                    "mix" => "two colors and the percent of the second: mix(@color.accent, @color.background, 40)",
                    _ => "one color: hover(@color.accent)",
                }
            ))
        };
        let number = |at: usize| -> Result<f32, ColorFailure> {
            arguments
                .get(at)
                .and_then(|text| text.trim().parse::<f32>().ok())
                .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
                .map(|value| value / 100.0)
                .ok_or_else(wrong)
        };
        let color = match (function, arguments) {
            ("lighter" | "darker" | "mix", []) | ("hover" | "pressed" | "weaker" | "stronger", [] | [_, _, ..]) => {
                return Err(wrong());
            }
            (_, [first, ..]) => self.value(first)?,
            (_, []) => return Err(wrong()),
        };
        match (function, arguments.len()) {
            ("lighter", 2) => Ok(lighter(color, number(1)?)),
            ("darker", 2) => Ok(lighter(color, -number(1)?)),
            ("mix", 3) => {
                let other = self.value(arguments.get(1).copied().unwrap_or_default())?;
                Ok(mix(color, other, number(2)?))
            }
            ("hover", 1) if lightness(color) > NEAR_WHITE => Ok(lighter(color, -0.03)),
            ("hover", 1) => Ok(lighter(color, 0.05)),
            ("pressed", 1) => Ok(lighter(color, -0.06)),
            ("weaker", 1) => Ok(mix(color, self.token("background")?, 0.5)),
            ("stronger", 1) => Ok(lighter(
                color,
                match self.scheme {
                    Scheme::Dark => 0.1,
                    Scheme::Light => -0.1,
                },
            )),
            _ => Err(wrong()),
        }
    }
}

/// `name(a, b, c)` as its name and its arguments, split at the commas outside nested parentheses.
fn call(text: &str) -> Option<(&str, Vec<&str>)> {
    let (function, rest) = text.split_once('(')?;
    let inside = rest.strip_suffix(')')?;
    let function = function.trim();
    if function.is_empty() || !function.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut arguments = Vec::new();
    let (mut depth, mut start) = (0_i32, 0);
    for (at, character) in inside.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                arguments.push(inside.get(start..at)?.trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    let last = inside.get(start..)?.trim();
    if !last.is_empty() || !arguments.is_empty() {
        arguments.push(last);
    }
    Some((function, arguments))
}

fn cycle_diagnostic(members: &[String]) -> Diagnostic {
    let listed = members
        .iter()
        .map(|name| format!("color.{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    Diagnostic::new(Code::AliasCycle, format!("color aliases form a cycle: {listed}"))
        .hint("make one of them a literal color such as `#1b1d23`")
        .with("tokens", DataValue::Text(listed))
}

pub(crate) fn color_diagnostic(name: &str, failure: &ColorFailure) -> Diagnostic {
    let token = DataValue::Text(format!("color.{name}"));
    match failure {
        ColorFailure::Invalid(error) => Diagnostic::new(Code::InvalidColor, format!("color.{name}: {error}"))
            .hint("example: \"#1b1d23\", \"#1b1d2380\" or \"lighter(@color.accent, 5)\"")
            .with("token", token),
        ColorFailure::Expression(problem) => Diagnostic::new(Code::InvalidColor, format!("color.{name}: {problem}"))
            .hint("lightness points and percents are numbers from 0 to 100")
            .with("token", token),
        ColorFailure::UnknownAlias(target) => Diagnostic::new(
            Code::UnknownAlias,
            format!("color.{name} refers to @{target}, which is not a color of this theme"),
        )
        .hint("an alias is written `@color.other_name`")
        .with("token", token),
        ColorFailure::Cycle(_) => {
            Diagnostic::new(Code::AliasCycle, format!("color.{name} is part of an alias cycle")).with("token", token)
        }
    }
}
