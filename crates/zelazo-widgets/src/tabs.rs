use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    Align, Dimension, Edges, EventKind, FlexDirection, ImageSource, LayoutStyle, NodeKey, Overflow, RevealFocus, Role,
    Size, State, Token,
    tokens::{color, radius, typography},
};

use crate::{
    fading_edges::fading_edges,
    icons::{Glyph, glyph},
    style::{boxed, veiled},
    tooltip::with_tooltip,
};

type Pick<Msg> = Arc<dyn Fn(usize) -> Msg + Send + Sync>;

/// A row of tabs over one panel that shows the content of the selected tab. The application keeps which tab is
/// selected and builds only that tab's content; Left and Right on a focused tab select its neighbour. A tab over which something dragged
/// (`Element::carries`) stays is selected too.
pub struct Tabs<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    labels: Vec<String>,
    selected: usize,
    disabled: bool,
    icons: Vec<Option<ImageSource>>,
    fades_into: Option<&'a str>,
    hints: Vec<Option<String>>,
    access_keys: Vec<Option<char>>,
    widest_label: Option<f32>,
}

/// The size of the icon before a tab's label.
const TAB_ICON: f32 = 16.0;

/// A close button is as tall as its glyph.
const TAB_CLOSE: f32 = 20.0;
const TAB_CLOSE_GLYPH: f32 = 14.0;

pub fn tabs<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    labels: impl IntoIterator<Item = impl Into<String>>,
    selected: usize,
) -> Tabs<'a> {
    Tabs {
        cx,
        key,
        labels: labels.into_iter().map(Into::into).collect(),
        selected,
        disabled: false,
        icons: Vec::new(),
        fades_into: None,
        hints: Vec::new(),
        access_keys: Vec::new(),
        widest_label: None,
    }
}

impl<'a> Tabs<'a> {
    /// A row wider than its room fades at the edges that hide more tabs, into the color token of what lies under it; see
    /// [`fading_edges`].
    #[must_use]
    pub fn fading_into(mut self, background: &'a str) -> Self {
        self.fades_into = Some(background);
        self
    }

    /// Disabled tabs look muted and ignore events; the panel still shows the selected tab's content.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The image source of the icon before each tab's label, in the order of the tabs; `None` or a missing entry
    /// leaves a tab without one.
    #[must_use]
    pub fn icons(mut self, sources: impl IntoIterator<Item = Option<impl Into<ImageSource>>>) -> Self {
        self.icons = sources.into_iter().map(|source| source.map(Into::into)).collect();
        self
    }

    /// What the hint of each tab says, in the order of the tabs: the path of a file whose tab has only its name; `None`
    /// or a missing entry leaves a tab without one.
    #[must_use]
    pub fn hints(mut self, hints: impl IntoIterator<Item = Option<impl Into<String>>>) -> Self {
        self.hints = hints.into_iter().map(|hint| hint.map(Into::into)).collect();
        self
    }

    /// The letter of each tab, in the order of the tabs, that selects it with Alt from anywhere in the window and is
    /// underlined in its label (`Element::access_key`); `None` or a missing entry leaves a tab without one.
    #[must_use]
    pub fn access_keys(mut self, letters: impl IntoIterator<Item = impl Into<Option<char>>>) -> Self {
        self.access_keys = letters.into_iter().map(Into::into).collect();
        self
    }

    /// Labels wider than `width` pixels are cut in their middle, so that one long name does not push the other tabs
    /// away; a tab with such a label and no hint of its own says it whole in one.
    #[must_use]
    pub fn widest_label(mut self, width: f32) -> Self {
        self.widest_label = Some(width);
        self
    }

    /// Only the row of tabs, with no panel under it, for tabs that switch something else (the files of an editor);
    /// pressing tab `i` sends `map(i)`.
    pub fn bar<Msg: 'static>(self, map: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        self.tab_list(&(Arc::new(map) as Pick<Msg>), None)
    }

    /// Like [`Self::bar`], with a close button (`{key}-tab-{i}-close`) on every tab that sends `close(i)`, as a click of
    /// the middle button on the tab does.
    pub fn closable_bar<Msg: 'static>(
        self,
        map: impl Fn(usize) -> Msg + Send + Sync + 'static,
        close: impl Fn(usize) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        self.tab_list(&(Arc::new(map) as Pick<Msg>), Some(&(Arc::new(close) as Pick<Msg>)))
    }

    /// Finishes the widget around `content`; pressing tab `i` sends `map(i)`. It is as high as its content; with
    /// `Element::takes_rest` it takes the room its column has left, and so does the panel, whose content may scroll in it.
    pub fn on_select<Msg: 'static>(
        self,
        content: Element<Msg>,
        map: impl Fn(usize) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let list = self.tab_list(&(Arc::new(map) as Pick<Msg>), None);
        self.with_panel(list, content)
    }

    /// Like [`Self::on_select`], with a close button on every tab that sends `close(i)`.
    pub fn on_select_closable<Msg: 'static>(
        self,
        content: Element<Msg>,
        map: impl Fn(usize) -> Msg + Send + Sync + 'static,
        close: impl Fn(usize) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let list = self.tab_list(&(Arc::new(map) as Pick<Msg>), Some(&(Arc::new(close) as Pick<Msg>)));
        self.with_panel(list, content)
    }

    fn tab_list<Msg: 'static>(&self, pick: &Pick<Msg>, close: Option<&Pick<Msg>>) -> Element<Msg> {
        if self.selected < self.labels.len() {
            self.cx.reveal_on_show(self.tab_key(self.selected).as_str());
        }
        let tab_row: Vec<Element<Msg>> = self
            .labels
            .iter()
            .enumerate()
            .map(|(index, label)| self.tab(index, label, pick, close))
            .collect();
        let list = Element::new(NodeKey::joined(self.key, "-tabs"), Role::TabList)
            .named(self.key.to_owned())
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                gap: self.cx.space(Space::Xs),
                // A row wider than its room (a phone in portrait) is a band moved by a drag instead of cut off.
                overflow_x: Overflow::ScrollHidden,
                ..LayoutStyle::default()
            })
            .drag_scrolls(None)
            .reveals_focus(RevealFocus::Nearest)
            .with_children(tab_row);
        match self.fades_into {
            Some(background) => fading_edges(self.cx, list, background),
            None => list,
        }
    }

    fn tab_key(&self, index: usize) -> NodeKey {
        NodeKey::formatted(format_args!("{}-tab-{index}", self.key))
    }

    fn with_panel<Msg: 'static>(self, list: Element<Msg>, content: Element<Msg>) -> Element<Msg> {
        let panel = Element::new(NodeKey::joined(self.key, "-panel"), Role::TabPanel)
            .named(self.labels.get(self.selected).cloned().unwrap_or_default())
            .layout(LayoutStyle {
                padding: Edges::all(self.cx.space(Space::Lg)),
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Md),
                grow: 1.0,
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(0.0),
                },
                ..LayoutStyle::default()
            })
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::MD))
            .child(content);
        Element::container(self.key)
            .layout(LayoutStyle {
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            })
            .with_children([list, panel])
    }

    fn tab<Msg: 'static>(
        &self,
        index: usize,
        label: &str,
        pick: &Pick<Msg>,
        close: Option<&Pick<Msg>>,
    ) -> Element<Msg> {
        let selected = index == self.selected;
        let mut style = if selected {
            boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM)
        } else if self.disabled {
            zelazo_ir::Style::default()
        } else {
            // The veil of a ghost button: clear at rest, and the pointer over it shows.
            veiled(self.cx)
        };
        style.foreground = Some(Token::new(if selected && !self.disabled {
            color::ON_SURFACE
        } else {
            color::ON_SURFACE_MUTED
        }));
        let key = self.tab_key(index);
        let pick = Arc::clone(pick);
        let tab = Element::new(key.clone(), Role::Tab)
            .named(label.to_owned())
            .state(State {
                selected,
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                direction: self.cx.row_direction(),
                padding: Edges::symmetric(self.cx.controls().padding_y, self.cx.space(Space::Md)),
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(self.cx.controls().height),
                },
                align_items: Align::Center,
                gap: self.cx.space(Space::Sm),
                shrink: 0.0,
                ..LayoutStyle::default()
            })
            .style(style)
            .with_children(self.icon(key.as_str(), index))
            .child(self.label(key.as_str(), label))
            .with_children(close.map(|close| Self::close_button(self.cx, key.as_str(), label, index, close)))
            .on_event(
                Handler::Map(Arc::new({
                    let pick = Arc::clone(&pick);
                    move |_| Some(pick(index))
                })),
                EventKind::Press,
            )
            .access_key(self.access_keys.get(index).copied().flatten());
        let tab = if selected { tab } else { tab.on_drag_rest(pick(index)) };
        let tab = match close.map(Arc::clone) {
            Some(close) => tab.on_middle_press(move |_| close(index)),
            None => tab,
        };
        match self.hint(index, label) {
            Some(hint) => with_tooltip(self.cx, key.as_str(), tab, hint),
            None => tab,
        }
    }
}

impl Tabs<'_> {
    fn label<Msg>(&self, key: &str, label: &str) -> Element<Msg> {
        let text = Element::text(NodeKey::joined(key, "-label"), label.to_owned());
        match self.widest_label {
            Some(widest) => text.ellipsis_middle().max_width(widest),
            None => text,
        }
    }

    fn hint(&self, index: usize, label: &str) -> Option<String> {
        let own = self.hints.get(index).cloned().flatten();
        own.or_else(|| {
            let widest = self.widest_label?;
            (self.cx.text_width(label, typography::BODY)? > widest).then(|| label.to_owned())
        })
    }

    fn icon<Msg>(&self, key: &str, index: usize) -> Option<Element<Msg>> {
        let source = self.icons.get(index)?.as_ref()?;
        Some(
            Element::image(NodeKey::joined(key, "-icon"), source.clone()).layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(TAB_ICON),
                    height: Dimension::Px(TAB_ICON),
                },
                shrink: 0.0,
                ..LayoutStyle::default()
            }),
        )
    }

    fn close_button<Msg: 'static>(
        cx: &ViewCx,
        key: &str,
        label: &str,
        index: usize,
        close: &Pick<Msg>,
    ) -> Element<Msg> {
        let close = Arc::clone(close);
        Element::new(NodeKey::joined(key, "-close"), Role::Button)
            .named(format!("Close {label}"))
            .layout(LayoutStyle {
                size: Size {
                    width: Dimension::Px(TAB_CLOSE),
                    height: Dimension::Px(TAB_CLOSE),
                },
                shrink: 0.0,
                justify: zelazo_ir::Justify::Center,
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(veiled(cx))
            .child(glyph(&format!("{key}-close-mark"), Glyph::Close, TAB_CLOSE_GLYPH))
            .on_press(close(index))
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::EventData;

    use super::*;

    fn built(selected: usize) -> zelazo_app::Built<usize> {
        let cx = ViewCx::default();
        tabs(&cx, "settings", ["General", "Display", "About"], selected)
            .on_select(Element::text("body", "content"), |index| index * 10)
            .build()
    }

    #[test]
    fn exactly_one_tab_is_selected_and_the_panel_carries_its_name() {
        let built = built(1);
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let flags: Vec<bool> = (0..3)
            .map(|i| {
                built
                    .node
                    .find(&NodeKey::new(format!("settings-tab-{i}")))
                    .is_some_and(|n| n.state.selected)
            })
            .collect();
        assert_eq!(flags, [false, true, false]);
        let panel = built.node.find(&NodeKey::new("settings-panel")).map(|n| n.role);
        assert_eq!(panel, Some(Role::TabPanel));
    }

    #[test]
    fn pressing_a_tab_sends_its_index() {
        let built = built(0);
        let press = built.handlers.get(&(NodeKey::new("settings-tab-2"), EventKind::Press));
        assert_eq!(press.and_then(|h| h.call(&EventData::Press)), Some(20));
    }

    #[test]
    fn disabled_tabs_are_flagged_and_muted() {
        let cx = ViewCx::default();
        let built = tabs(&cx, "t", ["A", "B"], 0)
            .disabled(true)
            .on_select(Element::text("body", ""), |index| index)
            .build();
        let tab = built.node.find(&NodeKey::new("t-tab-0"));
        assert!(tab.is_some_and(|node| node.state.disabled));
        let foreground = tab.and_then(|node| node.style.foreground.as_ref()).map(Token::as_str);
        assert_eq!(foreground, Some(color::ON_SURFACE_MUTED));
    }
}
