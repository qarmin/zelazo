//! Styles shared between nodes: the rows of a list and the buttons of a page keep one taffy style of 552 bytes.

use std::rc::Rc;

/// How many different styles a new one is compared with: siblings of a list repeat a few in turn.
const RECENT: usize = 4;

pub(crate) struct StylePool<S> {
    recent: Vec<Rc<S>>,
}

impl<S> Default for StylePool<S> {
    fn default() -> Self {
        Self { recent: Vec::new() }
    }
}

impl<S: PartialEq> StylePool<S> {
    /// `style`, shared with an equal one handed out lately.
    pub(crate) fn share(&mut self, style: S) -> Rc<S> {
        let at = self.position(&style);
        self.keep(at, || style)
    }

    /// Like `share`, cloning `style` only when no recent one equals it.
    pub(crate) fn share_clone(&mut self, style: &S) -> Rc<S>
    where
        S: Clone,
    {
        let at = self.position(style);
        self.keep(at, || style.clone())
    }

    fn position(&self, style: &S) -> Option<usize> {
        self.recent.iter().position(|kept| **kept == *style)
    }

    fn keep(&mut self, at: Option<usize>, make: impl FnOnce() -> S) -> Rc<S> {
        let shared = match at {
            Some(at) => self.recent.remove(at),
            None => Rc::new(make()),
        };
        self.recent.truncate(RECENT - 1);
        self.recent.insert(0, Rc::clone(&shared));
        shared
    }
}

#[cfg(test)]
mod tests {
    use taffy::{Dimension, Size, Style};

    use super::{RECENT, StylePool};

    fn wide(width: f32) -> Style {
        Style {
            size: Size {
                width: Dimension::length(width),
                height: Dimension::auto(),
            },
            ..Style::default()
        }
    }

    #[test]
    fn equal_styles_are_kept_once_while_they_are_recent() {
        let mut pool = StylePool::default();
        let first = pool.share(wide(10.0));
        let other = pool.share(wide(20.0));
        assert!(std::rc::Rc::ptr_eq(&first, &pool.share(wide(10.0))));
        assert!(!std::rc::Rc::ptr_eq(&first, &other));
        for width in 0..RECENT {
            pool.share(wide(100.0 + width as f32));
        }
        let again = pool.share(wide(10.0));
        assert!(!std::rc::Rc::ptr_eq(&first, &again));
        assert_eq!(*first, *again);
    }
}
