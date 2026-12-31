use zelazo_app::Element;
use zelazo_ir::{
    Dimension, LayoutStyle, NodeKey, Overflow, Polyline, Role, Size, Spin, State, Style, Value,
    tokens::{color, radius},
};

use crate::style::{boxed, token};

const BAR_HEIGHT: f32 = 8.0;

const BAR_MID: f32 = 0.5;
const BAR_SEGMENT: f32 = 0.3;
const BAR_PASS_MS: u32 = 1400;
const BAR_STEPS: u16 = 84;

const SPINNER_TURN_MS: u32 = 900;
const SPINNER_STEPS: u16 = 24;
const SPINNER_SWEEP: f32 = 270.0;
const SPINNER_START: f32 = -90.0;

const SKELETON_PASS_MS: u32 = 1600;
const SKELETON_STEPS: u16 = 48;

/// An arc that turns on the clock while something of unknown length is going on, `size` units wide. It is a progress
/// bar without a value in the tree. The turning is done by the window's animator, so it costs no view, layout or scene.
pub fn spinner<Msg>(key: &str, name: impl Into<String>, size: f32) -> Element<Msg> {
    let width = (size / 8.0).max(1.5);
    let radius = (size - width) / 2.0;
    let line = Polyline::arc([size / 2.0, size / 2.0], radius, SPINNER_START, SPINNER_SWEEP, width)
        .spinning(Spin::new(SPINNER_TURN_MS, SPINNER_STEPS));
    Element::new(key, Role::ProgressBar)
        .named(name.into())
        .state(State {
            busy: true,
            ..State::default()
        })
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Px(size),
                height: Dimension::Px(size),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .child(Element::line(NodeKey::joined(key, "-arc"), line).style(Style {
            foreground: Some(token(color::ACCENT)),
            ..Style::default()
        }))
}

/// A horizontal bar without a value: a segment slides along it, again and again, while something of unknown length
/// goes on. Like `spinner` it is a busy progress bar and the window's animator moves the segment.
pub fn indeterminate_bar<Msg>(key: &str, name: impl Into<String>) -> Element<Msg> {
    let segment = Polyline::new(vec![[0.0, BAR_MID], [BAR_SEGMENT, BAR_MID]], BAR_HEIGHT)
        .in_box()
        .butt()
        .spinning(Spin::sliding(BAR_PASS_MS, BAR_STEPS));
    let fill = Element::line(NodeKey::joined(key, "-segment"), segment)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            foreground: Some(token(color::ACCENT)),
            ..Style::default()
        });
    track(
        key,
        name.into(),
        State {
            busy: true,
            ..State::default()
        },
    )
    .child(fill)
}

/// A horizontal bar showing `value` from 0.0 to 1.0; anything else (NaN, infinite, outside the range) is clamped.
/// It is as wide as the column it is in; in a row, as the cell of a table, it has no width until it is given one or
/// grows (`Element::grow`).
pub fn progress_bar<Msg>(key: &str, name: impl Into<String>, value: f32) -> Element<Msg> {
    let shown = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    let fill = Element::container(NodeKey::joined(key, "-fill"))
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Percent(shown * 100.0),
                height: Dimension::Percent(100.0),
            },
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(boxed(color::ACCENT, None, radius::FULL));
    track(
        key,
        name.into(),
        State {
            value: Some(Value::Number(f64::from(shown))),
            ..State::default()
        },
    )
    .child(fill)
}

/// A gray box where content will be, `height` units high, with a band passing over it: put a few of them where
/// the lines and pictures of a page appear once they are loaded, so nothing jumps when they do. It is only drawn; the
/// box around them should be named for what is loading, for a reader of the tree. It is never wider than what it is
/// in; lines beside a picture need a column that may shrink (`min_size.width` 0). Like `spinner` the window's animator
/// moves the band.
pub fn skeleton<Msg>(key: &str, width: Dimension, height: f32) -> Element<Msg> {
    let band = Polyline::new(vec![[0.0, BAR_MID], [BAR_SEGMENT, BAR_MID]], height)
        .in_box()
        .butt()
        .spinning(Spin::sliding(SKELETON_PASS_MS, SKELETON_STEPS));
    let full = Size {
        width: Dimension::Percent(100.0),
        height: Dimension::Percent(100.0),
    };
    let band = Element::line(NodeKey::joined(key, "-band"), band)
        .layout(LayoutStyle {
            size: full,
            shrink: 0.0,
            ..LayoutStyle::default()
        })
        .style(Style {
            foreground: Some(token(color::BORDER)),
            ..Style::default()
        });
    Element::container(key)
        .layout(LayoutStyle {
            size: Size {
                width,
                height: Dimension::Px(height),
            },
            max_size: Size {
                width: Dimension::Percent(100.0),
                height: Dimension::Auto,
            },
            // A picture beside wide lines keeps its shape, the lines are what gives way.
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .style(boxed(color::SURFACE_VARIANT, None, radius::SM))
        .child(band)
}

fn track<Msg>(key: &str, name: String, state: State) -> Element<Msg> {
    Element::new(key, Role::ProgressBar)
        .named(name)
        .state(state)
        .layout(LayoutStyle {
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(BAR_HEIGHT),
            },
            shrink: 0.0,
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        })
        .style(boxed(color::SURFACE_VARIANT, None, radius::FULL))
}

#[cfg(test)]
mod tests {
    use zelazo_ir::NodeKey;

    use super::*;

    fn fill_percent(value: f32) -> (Option<Value>, Dimension) {
        let node = progress_bar::<u8>("p", "Saving", value).build().node;
        let fill = node.find(&NodeKey::new("p-fill")).expect("fill").layout.size.width;
        (node.state.value, fill)
    }

    #[test]
    fn the_fill_width_and_the_node_value_follow_the_progress() {
        assert_eq!(
            fill_percent(0.25),
            (Some(Value::Number(0.25)), Dimension::Percent(25.0))
        );
        assert_eq!(fill_percent(0.0).1, Dimension::Percent(0.0));
        assert_eq!(fill_percent(1.0).1, Dimension::Percent(100.0));
    }

    #[test]
    fn out_of_range_and_non_finite_values_are_clamped() {
        assert_eq!(fill_percent(-3.0).0, Some(Value::Number(0.0)));
        assert_eq!(fill_percent(7.0).0, Some(Value::Number(1.0)));
        assert_eq!(fill_percent(f32::NAN).0, Some(Value::Number(0.0)));
        assert_eq!(fill_percent(f32::INFINITY).0, Some(Value::Number(0.0)));
    }

    #[test]
    fn a_spinner_is_a_busy_named_progress_bar_without_a_value_around_one_turning_arc() {
        let built = spinner::<u8>("s", "Loading", 24.0).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!((built.node.role, built.node.state.value), (Role::ProgressBar, None));
        assert!(built.node.state.busy);
        assert_eq!(built.node.children.len(), 1);
    }

    #[test]
    fn an_indeterminate_bar_is_a_busy_named_progress_bar_without_a_value_around_one_sliding_segment() {
        let built = indeterminate_bar::<u8>("b", "Scanning").build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!((built.node.role, built.node.state.value), (Role::ProgressBar, None));
        assert!(built.node.state.busy);
        assert_eq!(built.node.children.len(), 1);
    }

    #[test]
    fn a_skeleton_has_the_size_asked_for_and_nothing_to_read() {
        let built = skeleton::<u8>("s", Dimension::Percent(60.0), 14.0).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!(
            built.node.layout.size,
            Size {
                width: Dimension::Percent(60.0),
                height: Dimension::Px(14.0)
            }
        );
        assert_eq!((built.node.role, built.node.name), (Role::Group, None));
    }

    #[test]
    fn the_bar_is_a_named_progress_bar_without_diagnostics() {
        let built = progress_bar::<u8>("p", "Saving", 0.5).build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!(
            (built.node.role, built.node.name),
            (Role::ProgressBar, Some("Saving".into()))
        );
    }
}
