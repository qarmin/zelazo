//! The boxes around a text field scroll to its caret when a key moved it out of sight: a text taller than the page it is
//! in, a field the user scrolled away from and types into again. The field itself scrolls its own text.
use zelazo_ir::{Node, NodeKey, Role};
use zelazo_layout::{Layout, NodeLayout, Point, Rect};

use crate::{HarnessCore, memory::is_caret, reveal::caret_step};

/// The field whose caret the next frame brings into sight.
#[derive(Debug)]
pub(crate) struct CaretWatch {
    field: NodeKey,
    /// Where the caret stood in the text when only its move counts: an editor of the application hears keys that do not
    /// move it, such as Ctrl+C.
    from: Option<Point>,
}

fn caret_node<'a>(root: &Node, layout: &'a Layout, field: &NodeKey) -> Option<&'a NodeLayout> {
    let mut caret = None;
    root.find(field)?.visit_indexed(|node, _| {
        if is_caret(node) {
            caret = Some(&node.key);
        }
    });
    layout.get(caret?)
}

impl HarnessCore {
    /// The caret of `field` is shown by the next frame, wherever the page around it is scrolled to.
    pub(crate) fn show_caret(&mut self, field: &NodeKey) {
        self.memory.caret_watch = Some(CaretWatch {
            field: field.clone(),
            from: None,
        });
    }

    /// The application is about to hear a key in `field`: if that moves the caret, the next frame shows it.
    pub(crate) fn watch_caret(&mut self, field: &NodeKey) {
        let layout = self.rendered.as_ref().map(|rendered| &rendered.layout);
        let from = layout.and_then(|layout| self.caret_in_text(layout, field));
        if let Some(from) = from {
            self.memory.caret_watch = Some(CaretWatch {
                field: field.clone(),
                from: Some(from),
            });
        }
    }

    fn caret_in_text(&self, layout: &Layout, field: &NodeKey) -> Option<Point> {
        let caret = caret_node(self.runtime.node(), layout, field)?.rect;
        let shown = layout.get(field)?.rect;
        let scrolled = self.runtime.ui().scroll.get(field).copied().unwrap_or_default();
        Some(Point {
            x: (f64::from(caret.x - shown.x) + scrolled.x) as f32,
            y: (f64::from(caret.y - shown.y) + scrolled.y) as f32,
        })
    }

    /// The next step of bringing the caret that is waited for into sight; `None` once it shows or cannot.
    pub(crate) fn caret_sight_step(&self, layout: &Layout) -> Option<(NodeKey, zelazo_app::ScrollOffset)> {
        let CaretWatch { field, from } = self.memory.caret_watch.as_ref()?;
        let (root, ui) = (self.runtime.node(), self.runtime.ui());
        if ui.focus.as_ref() != Some(field) || ui.selected_all.as_ref() == Some(field) {
            return None;
        }
        if from.is_some_and(|from| self.caret_in_text(layout, field) == Some(from)) {
            return None;
        }
        let caret = match root.find(field)?.role {
            Role::SelectableText => self.caret_of_read_text(layout, field)?,
            _ => caret_node(root, layout, field)?.rect,
        };
        caret_step(root, layout, ui, field, caret)
    }

    /// A text that is only read draws no caret: where the end of its selection stands.
    fn caret_of_read_text(&self, layout: &Layout, field: &NodeKey) -> Option<Rect> {
        let caret = self.runtime.ui().text.get(field)?.caret;
        Some(self.wrapped_in(layout, field)?.caret_rect(caret))
    }
}
