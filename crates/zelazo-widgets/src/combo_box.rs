//! A text field with a list of options under it that follows what is typed: Qt's editable `QComboBox` and `QCompleter`,
//! iced's `combo_box`, the `datalist` of HTML.

use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, Extent, Justify, Layer, LayoutStyle, NodeKey, Position, Role, Size, State,
    WritingDirection,
    tokens::{color, elevation, motion, radius},
};

use crate::{
    combo_state::{ComboInput, ComboMove, ComboOptions, ComboState},
    direction::under,
    ext::ElementExt,
    field_look::FieldLook,
    icons::{Glyph, glyph},
    option_sections::{OptionRow, option_rows, rows_to_reveal, title_row},
    style::{boxed, colored, token, veiled},
    text_input::text_input,
    virtual_list::virtual_list,
};

const OPTION_HEIGHT: f32 = 28.0;
const LIST_PADDING: f32 = 4.0;
const LIST_GAP: f32 = 4.0;
const ARROW_GLYPH: f32 = 14.0;
/// Between the arrow button and the border of the field it lies in.
const ARROW_RIM: f32 = 3.0;
/// The half shows that the list goes on.
const MOST_ROWS_SHOWN: f32 = 8.5;

type OnInput<Msg> = Arc<dyn Fn(ComboInput) -> Msg + Send + Sync>;

pub struct ComboBox<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    options: &'a ComboOptions,
    state: &'a ComboState,
    placeholder: Option<String>,
    no_matches: Option<String>,
    width_chars: Option<u32>,
    arrow: bool,
    disabled: bool,
    invalid: bool,
}

/// A text field with the options that match the text in a list under it. Up and Down open the list and move in it,
/// Enter takes the marked option, Escape closes the list; the focus stays in the field. The field has the key `key`,
/// the list `<key>-list` and an option `<key>-option-<index>`. A long list builds only the rows in view.
pub fn combo_box<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    options: &'a ComboOptions,
    state: &'a ComboState,
) -> ComboBox<'a> {
    ComboBox {
        cx,
        key,
        name: name.into(),
        options,
        state,
        placeholder: None,
        no_matches: None,
        width_chars: None,
        arrow: true,
        disabled: false,
        invalid: false,
    }
}

impl ComboBox<'_> {
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// A muted line in the list when no option matches; without it the list just goes away.
    #[must_use]
    pub fn no_matches(mut self, text: impl Into<String>) -> Self {
        self.no_matches = Some(text.into());
        self
    }

    /// The least width of the field in characters, as [`crate::TextInput::width_chars`].
    #[must_use]
    pub fn width_chars(mut self, chars: u32) -> Self {
        self.width_chars = Some(chars);
        self
    }

    /// Without the arrow it looks like any text field: a search or an address with suggestions.
    #[must_use]
    pub fn without_arrow(mut self) -> Self {
        self.arrow = false;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Finishes the widget; every edit, key and press sends `on_input`, which the application gives to
    /// [`ComboState::apply`] with the same options.
    pub fn build<Msg: 'static>(self, on_input: impl Fn(ComboInput) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        let on_input: OnInput<Msg> = Arc::new(on_input);
        let shown = if self.disabled {
            Vec::new()
        } else {
            self.state.shown(self.options)
        };
        let nothing_found = self.no_matches.as_ref().filter(|_| {
            // An empty set of options is said too: the list was asked for.
            self.state.is_open() && !self.disabled && shown.is_empty()
        });
        let listed = !shown.is_empty() || nothing_found.is_some();
        if self.state.is_open() && !self.disabled {
            self.cx.focus_on_show(self.key);
        }
        if self.state.was_replaced() {
            self.cx.caret_to_end_on_show(self.key);
        }
        let mut root = Element::container(self.box_key())
            .layout(LayoutStyle {
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .child(self.field(listed, &on_input));
        if self.arrow {
            root = root.child(self.arrow_button(&on_input));
        }
        if let Some(text) = nothing_found {
            root = root.child(self.popup(self.nothing_row(text)));
        } else if listed {
            root = root.child(self.popup(self.list(&shown, &on_input)));
        }
        if self.state.is_open() && !self.disabled {
            root = root.on_press_outside(on_input(ComboInput::Close));
        }
        root
    }

    /// The field with its arrow, whose width the list takes.
    fn box_key(&self) -> NodeKey {
        NodeKey::joined(self.key, "-box")
    }

    fn arrow_width(&self) -> f32 {
        ARROW_GLYPH + 2.0 * self.cx.space(Space::Sm)
    }

    fn field<Msg: 'static>(&self, listed: bool, on_input: &OnInput<Msg>) -> Element<Msg> {
        let mut look = FieldLook::of(self.cx);
        if self.arrow {
            let side = match self.cx.direction() {
                WritingDirection::Rtl => &mut look.padding.left,
                WritingDirection::Ltr => &mut look.padding.right,
            };
            *side = self.arrow_width();
        }
        let mut field = text_input(self.cx, self.key, self.name.clone(), self.state.text())
            .look(look)
            .disabled(self.disabled)
            .invalid(self.invalid);
        if let Some(placeholder) = &self.placeholder {
            field = field.placeholder(placeholder.clone());
        }
        if let Some(chars) = self.width_chars {
            field = field.width_chars(chars);
        }
        let (typed, entered, on_key) = (Arc::clone(on_input), Arc::clone(on_input), Arc::clone(on_input));
        let keys = FieldKeys {
            open: self.state.is_open(),
            reverts: self.options.is_only_options() && self.state.is_draft(),
        };
        field
            .build()
            .map_node(|mut node| {
                node.state.expanded = Some(listed);
                // As wide as its characters say or as its box is stretched, never as the text typed into it.
                node.layout.size.width = node.layout.min_size.width;
                node.layout.grow = 1.0;
                node
            })
            .on_input(move |text| typed(ComboInput::Text(text)))
            .on_submit(move |_| entered(ComboInput::Enter))
            .on_blur(on_input(ComboInput::Leave))
            .on_expand(on_input(ComboInput::Toggle))
            .on_key(move |key, modifiers| keys.input(key, modifiers).map(&*on_key))
    }

    fn arrow_button<Msg: 'static>(&self, on_input: &OnInput<Msg>) -> Element<Msg> {
        let (left, right) = match self.cx.direction() {
            WritingDirection::Rtl => (Some(ARROW_RIM), None),
            WritingDirection::Ltr => (None, Some(ARROW_RIM)),
        };
        let key = NodeKey::joined(self.key, "-arrow");
        Element::new(key.clone(), Role::Button)
            .named(self.name.clone())
            .state(State {
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(ARROW_RIM),
                    bottom: Some(ARROW_RIM),
                    left,
                    right,
                },
                size: Size {
                    width: Dimension::Px(self.arrow_width() - 2.0 * ARROW_RIM),
                    height: Dimension::Auto,
                },
                align_items: Align::Center,
                justify: Justify::Center,
                ..LayoutStyle::default()
            })
            .style(veiled(self.cx))
            // The field beside it keeps the focus and the caret.
            .keeps_focus()
            .on_press(on_input(ComboInput::Toggle))
            .child(glyph(&format!("{key}-glyph"), Glyph::ChevronDown, ARROW_GLYPH))
    }

    /// Puts a list in the popup layer under the field, or over it where the window leaves more room there.
    fn popup<Msg: 'static>(&self, list: Element<Msg>) -> Element<Msg> {
        // A popup is laid out in the window, so a percentage would be the window's.
        let width = self.cx.size(self.box_key().as_str()).map(|size| size.width);
        list.layer(Layer::Popup)
            .anchored(under(self.cx, LIST_GAP).fit())
            .keeps_focus()
            .map_node(|mut node| {
                node.layout.size.width = width.map_or(Dimension::Auto, Dimension::Px);
                node.layout.padding = Edges::all(LIST_PADDING);
                node.style.effects.elevation = Some(token(elevation::HIGH));
                node.style.effects.motion = Some(token(motion::QUICK));
                node
            })
    }

    fn list<Msg: 'static>(&self, shown: &[usize], on_input: &OnInput<Msg>) -> Element<Msg> {
        let key = format!("{}-list", self.key);
        let marked = self.state.marked_in(shown, self.options);
        let rows = option_rows(self.options.sections(), shown.iter().copied());
        let row_height = self.row_height();
        let content = row_height * rows.len() as f32 + 2.0 * LIST_PADDING;
        let height = content.min(row_height * MOST_ROWS_SHOWN + 2.0 * LIST_PADDING);
        virtual_list(self.cx, key.as_str(), self.name.clone(), rows.len(), row_height)
            // A reader counts the options, not the titles between them.
            .of_items(1, shown.len())
            .height(height)
            .scroll_to(self.state.reveals(), self.reveal(&key, &rows, marked, content, height))
            .build(|row| match rows.get(row) {
                Some(&OptionRow::Option(index)) => {
                    let titles = rows.iter().take(row).filter(|row| matches!(row, OptionRow::Title(_)));
                    self.option(index, row - titles.count(), marked == Some(index), on_input)
                }
                Some(&OptionRow::Title(section)) => {
                    title_row(self.key, self.options.sections(), section, self.row_layout())
                }
                None => Element::container(NodeKey::formatted(format_args!("{key}-none-{row}"))),
            })
    }

    /// The scroll at which the marked option shows, the top of the list without one.
    fn reveal(&self, key: &str, rows: &[OptionRow], marked: Option<usize>, content: f32, height: f32) -> f64 {
        let row_height = self.row_height();
        let padding = 2.0 * LIST_PADDING;
        // A list that was not laid out yet may be cut to the room in the window: one row is always there.
        let laid = self.cx.viewport(key).map(|size| size.height.min(height));
        let viewport = laid.unwrap_or(row_height + padding);
        let room = (viewport - padding) / row_height;
        let Some((first, count)) = marked.and_then(|marked| rows_to_reveal(rows, marked, room)) else {
            return 0.0;
        };
        let y = ensure_visible(
            self.cx.scroll(key).y,
            f64::from(row_height * first as f32),
            f64::from(row_height * count as f32 + padding),
            f64::from(content),
            f64::from(viewport),
        );
        y.min(f64::from(content - laid.unwrap_or(height)))
    }

    /// The option `index`, which is the one at `place` of those in the list.
    fn option<Msg: 'static>(&self, index: usize, place: usize, marked: bool, on_input: &OnInput<Msg>) -> Element<Msg> {
        let label = self.options.labels().get(index).cloned().unwrap_or_default();
        let style = if marked {
            boxed(color::SURFACE_VARIANT, None, radius::SM)
        } else {
            veiled(self.cx)
        };
        let key = NodeKey::formatted(format_args!("{}-option-{index}", self.key));
        Element::new(key.clone(), Role::ListItem)
            .named(label.clone())
            .state(State {
                selected: marked,
                extent: Some(Box::new(Extent::Item(place))),
                ..State::default()
            })
            .layout(self.row_layout())
            .style(style)
            .keeps_focus()
            .on_press(on_input(ComboInput::Pick(index)))
            .child(Element::text(NodeKey::joined(key.as_str(), "-label"), label).ellipsis())
    }

    fn nothing_row<Msg: 'static>(&self, text: &str) -> Element<Msg> {
        let key = NodeKey::joined(self.key, "-list");
        Element::new(key, Role::List)
            .named(self.name.clone())
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::SM))
            .child(
                Element::new(NodeKey::joined(self.key, "-no-matches"), Role::Status)
                    .layout(self.row_layout())
                    .child(
                        Element::text(NodeKey::joined(self.key, "-no-matches-text"), text.to_owned())
                            .style(colored(None, Some(color::ON_SURFACE_MUTED))),
                    ),
            )
    }

    fn row_height(&self) -> f32 {
        self.cx.line_box(OPTION_HEIGHT)
    }

    fn row_layout(&self) -> LayoutStyle {
        LayoutStyle {
            direction: self.cx.row_direction(),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(self.row_height()),
            },
            padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        }
    }
}

/// What the keys of the field do besides editing; the rest (and Escape with nothing to close) is left to others.
#[derive(Clone, Copy)]
struct FieldKeys {
    open: bool,
    reverts: bool,
}

impl FieldKeys {
    fn input(self, key: Key, modifiers: Modifiers) -> Option<ComboInput> {
        if modifiers.ctrl || modifiers.shift {
            return None;
        }
        match key {
            Key::Down => Some(ComboInput::Move(ComboMove::Next)),
            Key::Up => Some(ComboInput::Move(ComboMove::Previous)),
            Key::PageDown if self.open => Some(ComboInput::Move(ComboMove::PageDown)),
            Key::PageUp if self.open => Some(ComboInput::Move(ComboMove::PageUp)),
            Key::Escape if self.open => Some(ComboInput::Close),
            Key::Escape if self.reverts => Some(ComboInput::Revert),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "combo_box_tests.rs"]
mod tests;
