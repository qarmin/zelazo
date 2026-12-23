use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, CheckState, Edges, EventKind, Justify, LayoutStyle, NodeKey, Polyline, Position, Role, State,
    tokens::{color, radius},
};

use crate::style::{STOCK_MARK, boxed, colored, mark_ring, px};

/// Room for the focus ring that runs round the mark, which is drawn just outside it.
const RING_PADDING: (f32, f32) = (0.0, 2.0);
/// A switch's track is as high as its row, so its ring needs room above and below as well.
const SWITCH_RING_PADDING: f32 = 1.0;

const CHECK_WIDTH: f32 = 2.0;
/// The Material 3 check mark in a `STOCK_MARK` box: the center lines of its short and long stroke.
const CHECK_STROKES: [[[f32; 2]; 2]; 2] = [[[3.707, 9.293], [7.707, 13.293]], [[6.293, 13.293], [14.293, 5.293]]];
/// The bar of a mixed check box, in the same box.
const MIXED_STROKE: [[f32; 2]; 2] = [[4.0, 9.0], [14.0, 9.0]];
const CHECK_MARK_SUFFIX: &str = "-mark";

pub(crate) fn row_layout(cx: &ViewCx) -> LayoutStyle {
    LayoutStyle {
        direction: cx.row_direction(),
        gap: cx.space(Space::Sm),
        align_items: Align::Center,
        padding: Edges::symmetric(RING_PADDING.0, RING_PADDING.1),
        ..LayoutStyle::default()
    }
}

/// The label beside the mark.
pub(crate) fn label_of<Msg>(key: &str, text: &str) -> Element<Msg> {
    Element::text(NodeKey::joined(key, "-label"), text.to_owned())
}

fn check_state(checked: CheckState) -> State {
    State {
        checked: Some(checked),
        ..State::default()
    }
}

/// Pressing a toggle asks for the opposite of what it shows now; the application decides what to do with that.
fn toggle_handler<Msg: 'static>(current: bool, map: impl Fn(bool) -> Msg + Send + Sync + 'static) -> Handler<Msg> {
    Handler::Map(Arc::new(move |_| Some(map(!current))))
}

pub struct Checkbox<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    label: String,
    checked: CheckState,
    disabled: bool,
}

/// A check box: on, off, or [`CheckState::Mixed`] for one over several others of which only some are on
/// ([`CheckState::of_all`]).
pub fn checkbox<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    label: impl Into<String>,
    checked: impl Into<CheckState>,
) -> Checkbox<'a> {
    Checkbox {
        cx,
        key,
        label: label.into(),
        checked: checked.into(),
        disabled: false,
    }
}

impl Checkbox<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        let marked = self.checked != CheckState::Off;
        let (fill, border, mark) = match (marked, self.disabled) {
            (true, false) => (color::ACCENT, color::ACCENT, color::ON_ACCENT),
            (false, false) => (color::SURFACE, color::BORDER, color::ON_ACCENT),
            (true, true) => (color::BORDER, color::BORDER, color::ON_SURFACE_MUTED),
            (false, true) => (color::SURFACE_VARIANT, color::BORDER, color::ON_SURFACE_MUTED),
        };
        let side = self.cx.controls().mark;
        let scale = side / STOCK_MARK;
        let mut mark_box = Element::container(NodeKey::joined(self.key, "-box"))
            .layout(LayoutStyle {
                size: px(side, side),
                shrink: 0.0,
                justify: Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(boxed(fill, Some(border), radius::SM).part());
        if marked {
            let strokes: &[[[f32; 2]; 2]] = if self.checked == CheckState::Mixed {
                &[MIXED_STROKE]
            } else {
                &CHECK_STROKES
            };
            let strokes = strokes
                .iter()
                .map(|ends| ends.map(|[x, y]| [x * scale, y * scale]).to_vec());
            mark_box = mark_box.child(
                Element::line(
                    NodeKey::joined(self.key, CHECK_MARK_SUFFIX),
                    Polyline::strokes(strokes, CHECK_WIDTH * scale).butt(),
                )
                .layout(LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Some(0.0),
                        left: Some(0.0),
                        right: None,
                        bottom: None,
                    },
                    size: px(side, side),
                    ..LayoutStyle::default()
                })
                .style(colored(None, Some(mark))),
            );
        }
        let label = label_of(self.key, &self.label);
        Element::new(self.key, Role::Checkbox)
            .named(self.label)
            .state(State {
                disabled: self.disabled,
                ..check_state(self.checked)
            })
            .layout(row_layout(self.cx))
            .style(mark_ring())
            .with_children([mark_box, label])
    }

    /// Finishes the checkbox; `map` receives the value it should have after the press, which turns a mixed one on.
    pub fn on_toggle<Msg: 'static>(self, map: impl Fn(bool) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let current = self.checked == CheckState::On;
        self.build().on_event(toggle_handler(current, map), EventKind::Press)
    }
}

pub struct Switch<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    label: String,
    on: bool,
    disabled: bool,
}

pub fn switch<'a>(cx: &'a ViewCx, key: &'a str, label: impl Into<String>, on: bool) -> Switch<'a> {
    Switch {
        cx,
        key,
        label: label.into(),
        on,
        disabled: false,
    }
}

impl Switch<'_> {
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn build<Msg>(self) -> Element<Msg> {
        let (track_fill, thumb_fill) = match (self.on, self.disabled) {
            (true, false) => (color::ACCENT, color::ON_ACCENT),
            (false, false) => (color::SURFACE_VARIANT, color::ON_SURFACE_MUTED),
            (true, true) => (color::BORDER, color::ON_SURFACE_MUTED),
            // The theme turns a disabled node's `on_surface` into its muted `-disabled` color; `border` there would
            // become the track's own color and the thumb would vanish.
            (false, true) => (color::SURFACE_VARIANT, color::ON_SURFACE),
        };
        let justify = if self.on { Justify::End } else { Justify::Start };
        let sizes = self.cx.controls();
        let thumb = Element::container(NodeKey::joined(self.key, "-thumb"))
            .layout(LayoutStyle {
                size: px(sizes.switch_thumb, sizes.switch_thumb),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(boxed(thumb_fill, None, radius::FULL));
        let track = Element::container(NodeKey::joined(self.key, "-track"))
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                size: px(sizes.switch_width, sizes.switch_height),
                shrink: 0.0,
                padding: zelazo_ir::Edges::all((sizes.switch_height - sizes.switch_thumb) / 2.0),
                justify,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(boxed(track_fill, Some(color::BORDER), radius::FULL).part())
            .child(thumb);
        let label = label_of(self.key, &self.label);
        Element::new(self.key, Role::Switch)
            .named(self.label)
            .state(State {
                disabled: self.disabled,
                ..check_state(self.on.into())
            })
            .layout(LayoutStyle {
                padding: Edges::symmetric(SWITCH_RING_PADDING, RING_PADDING.1),
                ..row_layout(self.cx)
            })
            .style(mark_ring())
            .with_children([track, label])
    }

    pub fn on_toggle<Msg: 'static>(self, map: impl Fn(bool) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let current = self.on;
        self.build().on_event(toggle_handler(current, map), EventKind::Press)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::EventData;
    use zelazo_ir::{Node, NodeKey};

    use super::*;

    fn built<Msg: Clone>(element: Element<Msg>) -> zelazo_app::Built<Msg> {
        let built = element.build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        built
    }

    fn press<Msg: Clone>(built: &zelazo_app::Built<Msg>, key: &str) -> Option<Msg> {
        built
            .handlers
            .get(&(NodeKey::new(key), EventKind::Press))
            .and_then(|handler| handler.call(&EventData::Press))
    }

    #[test]
    fn a_checkbox_shows_its_state_and_asks_for_the_opposite_when_pressed() {
        let cx = ViewCx::default();
        let off = built(checkbox(&cx, "flag", "Flag", false).on_toggle(|value| value));
        let on = built(checkbox(&cx, "flag", "Flag", true).on_toggle(|value| value));
        assert_eq!(off.node.state.checked, Some(CheckState::Off));
        assert_eq!(on.node.state.checked, Some(CheckState::On));
        assert_eq!((press(&off, "flag"), press(&on, "flag")), (Some(true), Some(false)));
        assert!(
            on.node.find(&NodeKey::new("flag-mark")).is_some() && off.node.find(&NodeKey::new("flag-mark")).is_none()
        );
    }

    #[test]
    fn a_check_box_over_others_is_mixed_while_they_differ_and_a_press_turns_all_on() {
        let cx = ViewCx::default();
        let over = |items: &[bool]| CheckState::of_all(items.iter().copied());
        assert_eq!(over(&[]), CheckState::Off);
        assert_eq!(over(&[false, false]), CheckState::Off);
        assert_eq!(over(&[true, true]), CheckState::On);
        assert_eq!(over(&[false, true]), CheckState::Mixed);
        let mixed = built(checkbox(&cx, "all", "All", over(&[true, false])).on_toggle(|value| value));
        assert_eq!(mixed.node.state.checked, Some(CheckState::Mixed));
        assert_eq!(press(&mixed, "all"), Some(true));
        assert!(mixed.node.find(&NodeKey::new("all-mark")).is_some());
    }

    #[test]
    fn checkbox_visuals_follow_the_state_and_the_label_names_the_node() {
        let cx = ViewCx::default();
        let node = |checked| built(checkbox(&cx, "c", "Check me", checked).build::<u8>()).node;
        let fill_of = |node: &Node| {
            node.find(&NodeKey::new("c-box"))
                .and_then(|b| b.style.fill.as_ref().map(|t| t.as_str().to_owned()))
        };
        assert_eq!(fill_of(&node(true)).as_deref(), Some(color::ACCENT));
        assert_eq!(fill_of(&node(false)).as_deref(), Some(color::SURFACE));
        assert_eq!(node(false).name, Some("Check me".into()));
    }

    #[test]
    fn a_disabled_toggle_is_muted_whatever_it_shows() {
        let cx = ViewCx::default();
        let fill = |node: &Node, key: &str| {
            let part = node.find(&NodeKey::new(key)).unwrap();
            part.style.fill.as_ref().map(|token| token.as_str().to_owned())
        };
        for on in [false, true] {
            let check = built(checkbox(&cx, "c", "Check", on).disabled(true).build::<u8>()).node;
            let toggle = built(switch(&cx, "s", "Switch", on).disabled(true).build::<u8>()).node;
            for (node, part, label) in [(&check, "c-box", "c-label"), (&toggle, "s-track", "s-label")] {
                assert!(node.state.disabled);
                assert_ne!(fill(node, part).as_deref(), Some(color::ACCENT), "{part} on: {on}");
                let label = node.find(&NodeKey::new(label)).unwrap();
                assert!(
                    label.style.foreground.is_none(),
                    "the theme's on_surface-disabled mutes it"
                );
            }
            let enabled = built(switch(&cx, "s", "Switch", on).build::<u8>()).node;
            assert_ne!(fill(&enabled, "s-thumb"), fill(&toggle, "s-thumb"));
        }
    }

    #[test]
    fn a_switch_moves_its_thumb_and_recolors_its_track() {
        let cx = ViewCx::default();
        let state = |on| built(switch(&cx, "s", "Dark mode", on).build::<u8>()).node;
        let track = |node: &Node| {
            node.find(&NodeKey::new("s-track"))
                .map(|t| (t.layout.justify, t.style.fill.as_ref().map(|f| f.as_str().to_owned())))
        };
        assert_eq!(
            track(&state(true)),
            Some((Justify::End, Some(color::ACCENT.to_owned())))
        );
        assert_eq!(
            track(&state(false)),
            Some((Justify::Start, Some(color::SURFACE_VARIANT.to_owned())))
        );
        let pressed = built(switch(&cx, "s", "Dark mode", true).on_toggle(|value| value));
        assert_eq!(press(&pressed, "s"), Some(false));
        assert_eq!(pressed.node.role, Role::Switch);
    }

    #[test]
    fn disabled_toggles_are_flagged() {
        let cx = ViewCx::default();
        assert!(
            built(checkbox(&cx, "a", "A", true).disabled(true).build::<u8>())
                .node
                .state
                .disabled
        );
        assert!(
            built(switch(&cx, "b", "B", true).disabled(true).build::<u8>())
                .node
                .state
                .disabled
        );
    }
}
