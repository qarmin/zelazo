//! The slider and the color picker through the harness: drag, keys, hex typing, palette presses, literal colors.

use zelazo_app::{App, Element, Key, Modifiers, Task, ViewCx};
use zelazo_ir::{Dimension, FlexDirection, LayoutStyle, Overflow, Size};
use zelazo_test::{Harness, Selector};
use zelazo_theme::Color;
use zelazo_widgets::{ColorInput, ColorPickerState, PALETTE, color_picker};

struct Paint {
    state: ColorPickerState,
}

impl App for Paint {
    type Msg = ColorInput;

    fn update(&mut self, input: ColorInput) -> Task<ColorInput> {
        self.state.apply(input);
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<ColorInput> {
        color_picker(cx, "ink", "Ink", &self.state, |input| input)
    }
}

fn harness() -> Harness<Paint> {
    Harness::new(Paint {
        state: ColorPickerState::new(Color::rgb(0, 0, 0)),
    })
    .size(360, 480)
}

fn preview_fill(h: &mut Harness<Paint>) -> Option<Color> {
    let (list, _) = h.display_list().expect("a display list");
    list.commands.iter().find_map(|command| match &command.op {
        zelazo_scene::Op::Fill { color, .. } if command.key.as_str() == "ink-preview" => Some(*color),
        _ => None,
    })
}

#[test]
fn a_drag_along_a_slider_and_its_keys_set_the_channel() {
    let mut h = harness();
    let red = h.rect("ink-r").unwrap();
    let (y, start) = (red.y + red.height / 2.0, red.x + 8.0);
    h.drag(Selector::Point(start, y), Selector::Point(red.right() - 8.0, y))
        .unwrap();
    assert_eq!(h.app().state.color, Color::rgb(255, 0, 0));
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    h.press_key(Key::PageDown, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.color.r, 244);
    assert_eq!(h.app().state.hex, "#f40000");
    assert_eq!(
        preview_fill(&mut h),
        Some(Color::rgb(244, 0, 0)),
        "the preview shows the literal color"
    );
    h.assert_clean();
}

#[test]
fn typing_a_hex_code_and_pressing_a_swatch_change_the_color() {
    let mut h = harness();
    h.click("ink-hex").unwrap();
    h.press_key(Key::End, Modifiers::NONE).unwrap();
    for _ in 0..7 {
        h.press_key(Key::Backspace, Modifiers::NONE).unwrap();
    }
    h.type_text("ink-hex", "#3366").unwrap();
    assert_eq!(h.app().state.color, Color::rgb(0, 0, 0), "half typed");
    h.type_text("ink-hex", "cc").unwrap();
    assert_eq!(h.app().state.color, Color::rgb(0x33, 0x66, 0xcc));
    assert_eq!(h.text("ink-rgb").as_deref(), Some("rgb(51, 102, 204)"));
    let swatch = h.rect("ink-swatch-10").unwrap();
    h.click(Selector::Point(swatch.x + 4.0, swatch.y + 4.0)).unwrap();
    assert_eq!(h.app().state.color, PALETTE[10]);
    let (r, g) = (h.rect("ink-r").unwrap().x, h.rect("ink-g").unwrap().x);
    assert_eq!(r.to_bits(), g.to_bits(), "the sliders line up");
    h.assert_clean();
}

#[test]
fn the_shade_square_and_the_hue_strip_pick_by_pointer_and_keys_and_black_keeps_its_hue() {
    let mut h = harness();
    let hue = h.rect("ink-hue").unwrap();
    // A third of the way along the strip: green.
    h.click(Selector::Point(hue.x + hue.width / 3.0, hue.y + 4.0)).unwrap();
    assert_eq!(h.app().state.hue, 120);
    assert_eq!(
        h.app().state.color,
        Color::rgb(0, 0, 0),
        "black stays black, but keeps the hue"
    );
    let square = h.rect("ink-shade").unwrap();
    h.drag(
        Selector::Point(square.x + 4.0, square.bottom() - 4.0),
        Selector::Point(square.right() + 50.0, square.y - 50.0),
    )
    .unwrap();
    assert_eq!(
        h.app().state.color,
        Color::rgb(0, 255, 0),
        "dragged past the corner: full saturation and value"
    );
    h.press_key(Key::Down, Modifiers::NONE).unwrap();
    h.press_key(Key::Left, Modifiers::NONE).unwrap();
    let (_, saturation, value) = h.app().state.hsv();
    assert!(
        (saturation - 0.99).abs() < 0.01 && (value - 0.99).abs() < 0.01,
        "{saturation} {value}"
    );
    h.click("ink-hue").unwrap();
    h.press_key(Key::PageUp, Modifiers::NONE).unwrap();
    assert_eq!(h.app().state.hue, 190);
    assert_eq!(h.app().state.hex, h.app().state.color.to_hex());
    let swatch = h.rect("ink-swatch-3").unwrap();
    h.click(Selector::Point(swatch.x + 4.0, swatch.y + 4.0)).unwrap();
    assert_eq!(
        (h.app().state.color, h.app().state.hue),
        (Color::rgb(255, 255, 255), 190),
        "white has no hue"
    );
    h.assert_clean();
}

#[test]
fn a_disabled_picker_changes_nothing_for_presses_drags_keys_or_typing() {
    let mut h = Harness::new(Paint {
        state: ColorPickerState {
            disabled: true,
            ..ColorPickerState::new(Color::rgb(0, 0, 0))
        },
    })
    .size(360, 480);
    let red = h.rect("ink-r").unwrap();
    let y = red.y + red.height / 2.0;
    drop(h.drag(Selector::Point(red.x + 8.0, y), Selector::Point(red.right() - 8.0, y)));
    for key in ["ink-shade", "ink-hue", "ink-palette", "ink-hex"] {
        drop(h.click(key));
        drop(h.focus(key));
        drop(h.press_key(Key::Right, Modifiers::NONE));
    }
    drop(h.type_text("ink-hex", "ff"));
    assert_eq!(h.app().state.color, Color::rgb(0, 0, 0));
    let tree = h.tree().unwrap();
    for key in ["ink-shade", "ink-hue", "ink-palette", "ink-hex", "ink-r"] {
        assert!(
            tree.nodes.iter().any(|n| n.key.as_str() == key && n.state.disabled),
            "{key} is disabled"
        );
    }
}

#[test]
fn the_swatch_under_the_pointer_is_outlined() {
    let mut h = harness();
    let swatch = h.rect("ink-swatch-3").unwrap();
    h.hover(Selector::Point(swatch.x + 4.0, swatch.y + 4.0)).unwrap();
    let border = |h: &Harness<Paint>, key: &str| {
        h.runtime()
            .node()
            .find(&zelazo_ir::NodeKey::new(key))
            .and_then(|node| node.style.border.as_ref().map(|token| token.as_str().to_owned()))
    };
    assert_eq!(border(&h, "ink-swatch-3").as_deref(), Some("color.on_surface"));
    assert_eq!(border(&h, "ink-swatch-2").as_deref(), Some("color.border"));
    h.assert_clean();
}

#[test]
fn dragging_the_marker_down_past_the_bottom_right_corner_keeps_it_on_the_right() {
    let mut h = harness();
    let square = h.rect("ink-shade").unwrap();
    h.drag(
        Selector::Point(square.x + 20.0, square.y + 20.0),
        Selector::Point(square.right() + 60.0, square.bottom() + 60.0),
    )
    .unwrap();
    let state = &h.app().state;
    let (_, saturation, value) = state.hsv();
    assert_eq!(
        (saturation, value),
        (1.0, 0.0),
        "the corner is full saturation at no value"
    );
    let before = state.color;
    h.drag(
        Selector::Point(square.right() - 2.0, square.bottom() - 2.0),
        Selector::Point(square.right() + 90.0, square.bottom() + 5.0),
    )
    .unwrap();
    let (_, saturation, value) = h.app().state.hsv();
    assert_eq!((saturation, value), (1.0, 0.0));
    assert_eq!(h.app().state.color, before);
}

/// The picker in a page higher than its window, as on a phone.
struct ScrolledPaint(Paint);

impl App for ScrolledPaint {
    type Msg = ColorInput;

    fn update(&mut self, input: ColorInput) -> Task<ColorInput> {
        self.0.update(input)
    }

    fn view(&self, cx: &ViewCx) -> Element<ColorInput> {
        Element::container("page")
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                size: Size {
                    width: Dimension::Percent(100.0),
                    height: Dimension::Percent(100.0),
                },
                overflow_y: Overflow::Scroll,
                ..LayoutStyle::default()
            })
            .child(self.0.view(cx))
    }
}

#[test]
fn a_finger_that_drags_a_shade_in_a_page_that_scrolls_leaves_it_where_it_lifts() {
    let mut h = Harness::new(ScrolledPaint(Paint {
        state: ColorPickerState::new(Color::rgb(0, 0, 0)),
    }))
    .size(360, 260)
    .drag_scrolls(true);
    let square = h.rect("ink-shade").unwrap();
    h.drag(
        Selector::Point(square.x + 24.0, square.y + 14.0),
        Selector::Point(square.x + 120.0, square.y + 70.0),
    )
    .unwrap();
    assert_eq!(h.app().0.state.hsv(), (0.0, 0.5, 128.0 / 255.0));
    h.assert_clean();
}

#[test]
fn a_long_text_in_the_hex_field_moves_nothing() {
    let mut h = harness().size(800, 480);
    let before = h.rect("ink-summary").unwrap();
    h.type_text("ink-hex", &"a very long text ".repeat(8)).unwrap();
    assert_eq!(h.rect("ink-summary").unwrap(), before);
}
