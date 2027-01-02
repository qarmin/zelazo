//! Every command of an application in one searched list: the command palette of editors, Qt Creator's locator.

use std::sync::Arc;

use zelazo_app::{Element, Key, Modifiers, Space, ViewCx};
use zelazo_behavior::ensure_visible;
use zelazo_ir::{
    Align, Dimension, Edges, FlexDirection, Justify, Layer, LayoutStyle, NodeKey, Position, Role, Size, State, Style,
    tokens::{color, elevation, motion, radius, typography},
};

use crate::{
    combo_state::ComboMove,
    ext::ElementExt,
    key_caps::key_caps,
    palette_state::{Command, Found, PaletteInput, PaletteState},
    style::{boxed, colored, token, veiled},
    text_input::text_input,
    virtual_list::virtual_list,
};

const WIDTH: f32 = 560.0;
const ROW_HEIGHT: f32 = 32.0;
/// The half shows that the list goes on.
const MOST_ROWS_SHOWN: f32 = 9.5;
/// How far below the top of the window it opens.
const TOP: f32 = 64.0;

/// The words of a [`command_palette`], for a translation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteLabels {
    pub name: String,
    pub placeholder: String,
    pub nothing: String,
}

impl Default for PaletteLabels {
    fn default() -> Self {
        Self {
            name: "Commands".to_owned(),
            placeholder: "Type a command".to_owned(),
            nothing: "No such command".to_owned(),
        }
    }
}

/// The commands of an application over its window, found by a few letters ([`fuzzy_match`](crate::fuzzy_match)) of
/// their label or group; `None` while the palette is closed. The field takes the focus, the arrows and the page keys
/// move the mark, Enter or a press carries a command out, Escape or a press elsewhere closes, and the focus goes back
/// where it was. The keys are `<key>` for the field, `<key>-row-<place>` for a command by its place in `commands`.
pub fn command_palette<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    state: &PaletteState,
    commands: &[Command],
    on_input: impl Fn(PaletteInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    command_palette_labeled(cx, key, state, commands, &PaletteLabels::default(), on_input)
}

/// [`command_palette`] in the words of another language.
pub fn command_palette_labeled<Msg: Clone + Send + Sync + 'static>(
    cx: &ViewCx,
    key: &str,
    state: &PaletteState,
    commands: &[Command],
    labels: &PaletteLabels,
    on_input: impl Fn(PaletteInput) -> Msg + Send + Sync + 'static,
) -> Option<Element<Msg>> {
    let palette = Palette {
        cx,
        key,
        state,
        commands,
        labels,
        on_input: Arc::new(on_input),
    };
    state.is_open().then(|| palette.build())
}

struct Palette<'a, Msg> {
    cx: &'a ViewCx,
    key: &'a str,
    state: &'a PaletteState,
    commands: &'a [Command],
    labels: &'a PaletteLabels,
    on_input: Arc<dyn Fn(PaletteInput) -> Msg + Send + Sync>,
}

impl<Msg: Clone + Send + Sync + 'static> Palette<'_, Msg> {
    fn part(&self, name: &str) -> NodeKey {
        NodeKey::joined(self.key, name)
    }

    fn build(&self) -> Element<Msg> {
        let found = self.state.found(self.commands);
        let under = if found.is_empty() {
            self.nothing()
        } else {
            self.list(&found)
        };
        let mut style = boxed(color::SURFACE, Some(color::BORDER), radius::MD);
        style.effects.elevation = Some(token(elevation::HIGH));
        style.effects.motion = Some(token(motion::QUICK));
        let close = (self.on_input)(PaletteInput::Close);
        let escape = close.clone();
        let card = Element::new(self.part("-card"), Role::Dialog)
            .named(self.labels.name.clone())
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Sm),
                padding: Edges::all(self.cx.space(Space::Sm)),
                size: Size {
                    width: Dimension::Px(self.cx.beside_text(WIDTH)),
                    height: Dimension::Auto,
                },
                ..LayoutStyle::default()
            })
            .style(style)
            // Never a Tab stop of its own, for all the key handler it has.
            .keeps_focus()
            .on_key(move |key, _| (key == Key::Escape).then(|| escape.clone()))
            .on_press_outside(close)
            .child(self.field())
            .child(under);
        self.over_window(card)
    }

    fn over_window(&self, card: Element<Msg>) -> Element<Msg> {
        let side = self.cx.space(Space::Md);
        Element::container(self.part("-backdrop"))
            .layer(Layer::Modal)
            .layout(LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    top: Some(0.0),
                    right: Some(0.0),
                    bottom: Some(0.0),
                    left: Some(0.0),
                },
                padding: Edges {
                    top: TOP,
                    ..Edges::all(side)
                },
                justify: Justify::Center,
                align_items: Align::Start,
                ..LayoutStyle::default()
            })
            .child(card)
    }

    fn field(&self) -> Element<Msg> {
        self.cx.focus_on_show(self.key);
        let (typed, entered, moved) = (
            Arc::clone(&self.on_input),
            Arc::clone(&self.on_input),
            Arc::clone(&self.on_input),
        );
        text_input(self.cx, self.key, self.labels.name.clone(), self.state.text())
            .placeholder(self.labels.placeholder.clone())
            .build()
            .on_input(move |text| typed(PaletteInput::Text(text)))
            .on_submit(move |_| entered(PaletteInput::Enter))
            .on_key(move |key, modifiers| {
                let step = match key {
                    _ if modifiers != Modifiers::NONE => None,
                    Key::Down => Some(ComboMove::Next),
                    Key::Up => Some(ComboMove::Previous),
                    Key::PageDown => Some(ComboMove::PageDown),
                    Key::PageUp => Some(ComboMove::PageUp),
                    _ => None,
                }?;
                Some(moved(PaletteInput::Move(step)))
            })
    }

    fn nothing(&self) -> Element<Msg> {
        let text = Element::text(self.part("-nothing-text"), self.labels.nothing.clone())
            .style(colored(None, Some(color::ON_SURFACE_MUTED)));
        Element::new(self.part("-nothing"), Role::Status)
            .layout(self.row_layout())
            .child(text)
    }

    fn list(&self, found: &[Found]) -> Element<Msg> {
        let key = self.part("-list");
        let marked = self.state.marked_row(found);
        let row_height = self.cx.line_box(ROW_HEIGHT);
        let content = row_height * found.len() as f32;
        let height = content.min(row_height * MOST_ROWS_SHOWN);
        let shown = self
            .cx
            .viewport(key.as_str())
            .map_or(height, |size| size.height.min(height));
        let y = ensure_visible(
            self.cx.scroll(key.as_str()).y,
            f64::from(row_height) * marked as f64,
            f64::from(row_height),
            f64::from(content),
            f64::from(shown),
        );
        virtual_list(self.cx, key.as_str(), self.labels.name.clone(), found.len(), row_height)
            .height(height)
            .scroll_to(self.state.reveals(), y)
            .build(|row| {
                let command = found
                    .get(row)
                    .and_then(|found| Some((found, self.commands.get(found.index)?)));
                match command {
                    Some((found, command)) => self.row(found, command, row == marked),
                    None => Element::container(NodeKey::formatted(format_args!("{}-none-{row}", self.key))),
                }
            })
            .map_node(|mut node| {
                node.layout.padding = Edges::default();
                node.style.fill = None;
                node.style.border = None;
                node
            })
    }

    fn row(&self, found: &Found, command: &Command, marked: bool) -> Element<Msg> {
        let key = NodeKey::formatted(format_args!("{}-row-{}", self.key, found.index));
        let part = |name: &str| NodeKey::joined(key.as_str(), name);
        let style = if marked {
            boxed(color::SURFACE_VARIANT, None, radius::SM)
        } else {
            veiled(self.cx)
        };
        let label = Element::text(part("-label"), command.label.clone())
            .style(lit(found, 0, command.label.len(), Style::default()))
            .ellipsis();
        let mut group = colored(None, Some(color::ON_SURFACE_MUTED));
        group.typography = Some(token(typography::CAPTION));
        let group = (!command.group.is_empty()).then(|| {
            let start = command.label.len() + 1;
            Element::text(part("-group"), command.group.clone())
                .style(lit(found, start, command.group.len(), group))
                .ellipsis()
        });
        let space = Element::container(part("-space")).grow();
        let keys = command
            .chord
            .map(|chord| key_caps(self.cx, part("-keys").as_str(), chord));
        Element::new(key.clone(), Role::ListItem)
            .named(command.label.clone())
            .state(State {
                selected: marked,
                ..State::default()
            })
            .layout(LayoutStyle {
                padding: Edges::symmetric(0.0, self.cx.space(Space::Md)),
                ..self.row_layout()
            })
            .style(style)
            .keeps_focus()
            .on_press((self.on_input)(PaletteInput::Pick(found.index)))
            .child(label)
            .with_children(group)
            .child(space)
            .with_children(keys)
    }

    fn row_layout(&self) -> LayoutStyle {
        LayoutStyle {
            direction: self.cx.row_direction(),
            size: Size {
                width: Dimension::Auto,
                height: Dimension::Px(self.cx.line_box(ROW_HEIGHT)),
            },
            padding: Edges::symmetric(0.0, self.cx.space(Space::Sm)),
            gap: self.cx.space(Space::Sm),
            align_items: Align::Center,
            shrink: 0.0,
            ..LayoutStyle::default()
        }
    }
}

/// `style` with the found letters of the `length` bytes from `start` of what was searched in the accent color.
fn lit(found: &Found, start: usize, length: usize, style: Style) -> Style {
    let inside = |at: usize| at.clamp(start, start + length) - start;
    found
        .matched
        .ranges
        .iter()
        .map(|range| inside(range.start)..inside(range.end))
        .filter(|range| !range.is_empty())
        .fold(style, |style, range| style.text_color(range, token(color::ACCENT_TEXT)))
}
