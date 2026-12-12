use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::tokens::{color, radius};
use zelazo_ir::{Align, Dimension, Edges, EventKind, FlexDirection, LayoutStyle, Role, Size, State, Token};

use crate::style::boxed;

type Pick<Msg> = Arc<dyn Fn(usize) -> Msg + Send + Sync>;

/// A row of tabs over one panel that shows the content of the selected tab. The application keeps which tab is
/// selected and builds only that tab's content; Left and Right on a focused tab select its neighbour.
pub struct Tabs<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    labels: Vec<String>,
    selected: usize,
    disabled: bool,
}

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
    }
}

impl Tabs<'_> {
    /// Disabled tabs look muted and ignore events; the panel still shows the selected tab's content.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Finishes the widget around `content`; pressing tab `i` sends `map(i)`.
    pub fn on_select<Msg: 'static>(
        self,
        content: Element<Msg>,
        map: impl Fn(usize) -> Msg + Send + Sync + 'static,
    ) -> Element<Msg> {
        let pick: Pick<Msg> = Arc::new(map);
        let tab_row: Vec<Element<Msg>> = self
            .labels
            .iter()
            .enumerate()
            .map(|(index, label)| self.tab(index, label, &pick))
            .collect();
        let list = Element::new(format!("{}-tabs", self.key), Role::TabList)
            .named(self.key.to_owned())
            .layout(LayoutStyle {
                gap: self.cx.space(Space::Xs),
                ..LayoutStyle::default()
            })
            .with_children(tab_row);
        let panel = Element::new(format!("{}-panel", self.key), Role::TabPanel)
            .named(self.labels.get(self.selected).cloned().unwrap_or_default())
            .layout(LayoutStyle {
                padding: Edges::all(self.cx.space(Space::Lg)),
                direction: FlexDirection::Column,
                gap: self.cx.space(Space::Md),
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

    fn tab<Msg: 'static>(&self, index: usize, label: &str, pick: &Pick<Msg>) -> Element<Msg> {
        let selected = index == self.selected;
        let mut style = if selected {
            boxed(color::SURFACE_VARIANT, Some(color::BORDER), radius::SM)
        } else if self.disabled {
            zelazo_ir::Style::default()
        } else {
            // The veil of a ghost button: clear at rest, and the pointer over it shows.
            boxed(color::GHOST, None, radius::SM)
        };
        style.foreground = Some(Token::new(if selected && !self.disabled {
            color::ON_SURFACE
        } else {
            color::ON_SURFACE_MUTED
        }));
        let key = format!("{}-tab-{index}", self.key);
        let pick = Arc::clone(pick);
        Element::new(key.as_str(), Role::Tab)
            .named(label.to_owned())
            .state(State {
                selected,
                disabled: self.disabled,
                ..State::default()
            })
            .layout(LayoutStyle {
                padding: Edges::symmetric(self.cx.controls().padding_y, self.cx.space(Space::Md)),
                min_size: Size {
                    width: Dimension::Auto,
                    height: Dimension::Px(self.cx.controls().height),
                },
                align_items: Align::Center,
                ..LayoutStyle::default()
            })
            .style(style)
            .child(Element::text(format!("{key}-label"), label.to_owned()))
            .on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press)
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::EventData;
    use zelazo_ir::NodeKey;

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
