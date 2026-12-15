use std::sync::Arc;

use zelazo_app::{Element, Handler, Space, ViewCx};
use zelazo_ir::{
    BORDER_WIDTH, Dimension, Edges, EventKind, FlexDirection, LayoutStyle, NodeKey, Overflow, Role, State,
    tokens::{color, radius},
};

use crate::style::boxed;

/// A vertical list of text rows with one selected. Use `behavior::ListSelection` for the keyboard moves.
pub struct SelectList<'a> {
    cx: &'a ViewCx,
    key: &'a str,
    name: String,
    items: Vec<String>,
    selected: Option<usize>,
}

pub fn select_list<'a>(
    cx: &'a ViewCx,
    key: &'a str,
    name: impl Into<String>,
    items: impl IntoIterator<Item = impl Into<String>>,
    selected: Option<usize>,
) -> SelectList<'a> {
    SelectList {
        cx,
        key,
        name: name.into(),
        items: items.into_iter().map(Into::into).collect(),
        selected,
    }
}

type Pick<Msg> = Arc<dyn Fn(usize) -> Msg + Send + Sync>;

impl SelectList<'_> {
    pub fn build<Msg: 'static>(self) -> Element<Msg> {
        self.assemble(None)
    }

    /// Finishes the list; pressing row `i` sends `map(i)`.
    pub fn on_select<Msg: 'static>(self, map: impl Fn(usize) -> Msg + Send + Sync + 'static) -> Element<Msg> {
        self.assemble(Some(&(Arc::new(map) as Pick<Msg>)))
    }

    fn assemble<Msg: 'static>(self, pick: Option<&Pick<Msg>>) -> Element<Msg> {
        let layout = LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(BORDER_WIDTH),
            overflow_x: Overflow::Clip,
            overflow_y: Overflow::Clip,
            ..LayoutStyle::default()
        };
        let rows: Vec<Element<Msg>> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| self.row(index, item, pick))
            .collect();
        Element::new(self.key, Role::List)
            .named(self.name)
            .layout(layout)
            .style(boxed(color::SURFACE, Some(color::BORDER), radius::SM))
            .with_children(rows)
    }

    fn row<Msg: 'static>(&self, index: usize, item: &str, pick: Option<&Pick<Msg>>) -> Element<Msg> {
        let selected = self.selected == Some(index);
        let key = NodeKey::formatted(format_args!("{}-{index}", self.key));
        let sizes = self.cx.controls();
        let layout = LayoutStyle {
            padding: Edges::symmetric(sizes.padding_y, self.cx.space(Space::Md)),
            min_size: zelazo_ir::Size {
                width: Dimension::Auto,
                height: Dimension::Px(sizes.height),
            },
            align_items: zelazo_ir::Align::Center,
            ..LayoutStyle::default()
        };
        let row = Element::new(key.clone(), Role::ListItem)
            .named(item.to_owned())
            .state(State {
                selected,
                ..State::default()
            })
            .layout(layout)
            .style(boxed(color::SURFACE, None, radius::SM))
            .child(Element::text(NodeKey::joined(key.as_str(), "-label"), item.to_owned()));
        match pick {
            Some(pick) => {
                let pick = Arc::clone(pick);
                row.on_event(Handler::Map(Arc::new(move |_| Some(pick(index)))), EventKind::Press)
            }
            None => row,
        }
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::EventData;
    use zelazo_ir::NodeKey;

    use super::*;

    #[test]
    fn rows_are_list_items_with_the_selected_one_flagged() {
        let cx = ViewCx::default();
        let built = select_list(&cx, "files", "Files", ["a.txt", "b.txt", "c.txt"], Some(1))
            .build::<u8>()
            .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        assert_eq!(built.node.role, Role::List);
        assert_eq!(built.node.children.len(), 3);
        let flags: Vec<bool> = built.node.children.iter().map(|row| row.state.selected).collect();
        assert_eq!(flags, [false, true, false]);
        let fills: Vec<&str> = built
            .node
            .children
            .iter()
            .filter_map(|row| row.style.fill.as_ref().map(zelazo_ir::Token::as_str))
            .collect();
        assert_eq!(
            fills,
            [color::SURFACE; 3],
            "the theme's surface-selected paints the selected one"
        );
        assert_eq!(built.node.at_idx(&[2]).map(|row| row.key.as_str()), Some("files-2"));
    }

    #[test]
    fn pressing_a_row_sends_its_index() {
        let cx = ViewCx::default();
        let built = select_list(&cx, "files", "Files", ["a", "b", "c"], None)
            .on_select(|index| index * 10)
            .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let press = |key: &str| {
            built
                .handlers
                .get(&(NodeKey::new(key), EventKind::Press))
                .and_then(|h| h.call(&EventData::Press))
        };
        assert_eq!((press("files-0"), press("files-2")), (Some(0), Some(20)));
        assert_eq!(press("files"), None, "the list itself is not pressable");
        let plain = select_list(&cx, "x", "X", ["a"], None).build::<u8>().build();
        assert!(plain.handlers.is_empty());
    }

    #[test]
    fn an_empty_list_is_still_a_valid_named_container() {
        let cx = ViewCx::default();
        let built = select_list(&cx, "none", "Nothing", Vec::<String>::new(), None)
            .build::<u8>()
            .build();
        assert!(built.node.children.is_empty() && built.diagnostics.is_empty());
    }
}
