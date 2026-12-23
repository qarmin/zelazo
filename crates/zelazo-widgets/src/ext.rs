use zelazo_app::Element;
use zelazo_ir::{Node, Shown, Value};

/// Shortcuts for text fields on top of `Element`'s generic event handlers.
pub trait ElementExt<Msg>: Sized {
    /// The new text after every edit.
    #[must_use]
    fn on_input(self, map: impl Fn(String) -> Msg + Send + Sync + 'static) -> Self;

    /// Every node of the element that hears the pointer painted as `shown`, wherever the pointer and the focus are: a
    /// page of widget states shows a whole widget hovered, pressed or focused beside the same widget at rest. Focused
    /// poses only the nodes that can take the focus, and a box round a field that shows the field's focus.
    #[must_use]
    fn shown_as(self, shown: Shown) -> Self;
}

impl<Msg: 'static> ElementExt<Msg> for Element<Msg> {
    fn on_input(self, map: impl Fn(String) -> Msg + Send + Sync + 'static) -> Self {
        self.on_change(move |value| match value {
            Value::Text(text) => map(text),
            Value::Number(number) => map(number.to_string()),
            _ => map(String::new()),
        })
    }

    fn shown_as(self, shown: Shown) -> Self {
        fn pose(node: &mut Node, shown: Shown) {
            let boxes = node
                .forward_focus
                .as_deref()
                .is_some_and(|target| node.find(target).is_some());
            let posed = boxes
                || match shown {
                    Shown::Focused => zelazo_behavior::is_focusable(node),
                    Shown::Hovered | Shown::Pressed => node.listens.interactive(),
                };
            if posed {
                node.style = std::mem::take(&mut node.style).shown_as(shown);
            }
            for child in &mut node.children {
                pose(child, shown);
            }
        }
        self.map_node(|mut node| {
            pose(&mut node, shown);
            node
        })
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::EventData;
    use zelazo_ir::{EventKind, NodeKey, Role};

    use super::*;

    #[test]
    fn on_input_receives_the_text_of_a_change_event() {
        let built = Element::new("name", Role::TextInput)
            .named("Name")
            .on_input(|text| format!("typed {text}"))
            .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let handler = built.handlers.get(&(NodeKey::new("name"), EventKind::Change)).unwrap();
        assert_eq!(
            handler.call(&EventData::Change(Value::Text("ab".into()))).as_deref(),
            Some("typed ab")
        );
        assert_eq!(
            handler.call(&EventData::Change(Value::Number(2.5))).as_deref(),
            Some("typed 2.5")
        );
        assert_eq!(handler.call(&EventData::Press), None);
    }

    #[test]
    fn shown_as_poses_the_nodes_that_hear_the_pointer_and_no_other() {
        let built = Element::<()>::container("card")
            .with_children([
                Element::new("ok", Role::Button).named("OK").on_press(()),
                Element::text("note", "a note"),
            ])
            .shown_as(Shown::Pressed)
            .build();
        assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
        let shown = |key: &str| built.node.find(&NodeKey::new(key)).unwrap().style.effects.shown;
        assert_eq!(shown("ok"), Some(Shown::Pressed));
        assert_eq!((shown("card"), shown("note")), (None, None));
    }

    #[test]
    fn shown_as_focused_leaves_out_what_cannot_take_the_focus() {
        let built = Element::<()>::container("table")
            .on_press(())
            .child(Element::container("grip").on_drag(|_| ()).keeps_focus())
            .shown_as(Shown::Focused)
            .build();
        let shown = |key: &str| built.node.find(&NodeKey::new(key)).unwrap().style.effects.shown;
        assert_eq!((shown("table"), shown("grip")), (Some(Shown::Focused), None));
    }
}
