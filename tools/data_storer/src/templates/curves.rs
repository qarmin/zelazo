//! The motion curves of a screen as small inline SVG plots: both sides on one time axis, before dashed grey, after
//! blue, so another easing, length or end shows at a glance next to the sentences.

use maud::{Markup, html};

use crate::tapes::MotionCurve;

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 90.0;
const PAD_LEFT: f32 = 34.0;
const PAD: f32 = 6.0;
const PAD_BOTTOM: f32 = 16.0;

fn points(curve: &MotionCurve, values: &[Option<f32>], (low, high): (f32, f32)) -> String {
    let end = curve.at_ms.last().copied().unwrap_or(0).max(1) as f32;
    let span = (high - low).max(f32::EPSILON);
    curve
        .at_ms
        .iter()
        .zip(values)
        .filter_map(|(at, value)| {
            let value = (*value)?;
            let x = PAD_LEFT + (WIDTH - PAD_LEFT - PAD) * (*at as f32) / end;
            let y = PAD + (HEIGHT - PAD - PAD_BOTTOM) * (1.0 - (value - low) / span);
            Some(format!("{x:.1},{y:.1}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn plot(curve: &MotionCurve) -> Markup {
    let values = curve.before.iter().chain(&curve.after).filter_map(|value| *value);
    let (low, high) = values.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), value| {
        (low.min(value), high.max(value))
    });
    let (low, high) = if !low.is_finite() {
        (0.0, 1.0)
    } else if high - low < 1e-3 {
        (low - 1.0, high + 1.0)
    } else {
        (low, high)
    };
    let end = curve.at_ms.last().copied().unwrap_or(0);
    let bottom = HEIGHT - PAD_BOTTOM;
    html! {
        figure class="motion-curve" {
            figcaption { (curve.title) }
            svg width=(WIDTH) height=(HEIGHT) viewBox=(format!("0 0 {WIDTH} {HEIGHT}")) role="img" {
                text x="2" y=(PAD + 8.0) { (format!("{high}")) }
                text x="2" y=(bottom) { (format!("{low}")) }
                text x=(PAD_LEFT) y=(HEIGHT - 3.0) { "0" }
                text x=(WIDTH - 60.0) y=(HEIGHT - 3.0) { (format!("{end} ms")) }
                polyline class="before" points=(points(curve, &curve.before, (low, high))) {}
                polyline class="after" points=(points(curve, &curve.after, (low, high))) {}
            }
        }
    }
}

pub fn curves(curves: &[MotionCurve]) -> Markup {
    html! {
        @if !curves.is_empty() {
            div class="motion-curves" {
                @for curve in curves { (plot(curve)) }
                p class="motion-legend" { span class="before" { "before" } " " span class="after" { "after" } }
            }
        }
    }
}
