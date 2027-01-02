use std::{
    cell::RefCell,
    sync::{Arc, Mutex, PoisonError},
};

use zelazo_ir::{Node, Primitive, Size, TextContent, TextOverflow, TextPlacement, Token, WritingDirection};
use zelazo_layout::{Available, Measure};
use zelazo_theme::{Theme, Typography};

use crate::{carets::painted, engine::TextEngine};

/// One engine shared by layout (measuring) and painting (shaping), so both see the same cache and the same line breaks.
#[derive(Clone, Default)]
pub struct SharedText(Arc<Mutex<TextEngine>>);

impl SharedText {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(TextEngine::new())))
    }

    pub fn with<R>(&self, work: impl FnOnce(&mut TextEngine) -> R) -> R {
        work(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// A new engine with this one's added fonts and the system's fonts as a fallback; for a window.
    #[cfg(feature = "system-fonts")]
    pub fn with_system_fonts(&self) -> Self {
        Self(Arc::new(Mutex::new(
            self.with(|engine| engine.with_system_fonts_like()),
        )))
    }

    /// A new engine with the same fonts, nothing cached: for a harness that is about to add fonts of its own.
    pub fn private_copy(&self) -> Self {
        #[cfg(feature = "system-fonts")]
        if self.with(|engine| engine.uses_system_fonts()) {
            return self.with_system_fonts();
        }
        let mut engine = TextEngine::new();
        for data in self.with(|engine| engine.added_fonts()) {
            drop(engine.add_font(data));
        }
        engine.take_han(self.with(|engine| engine.han_variant()));
        Self(Arc::new(Mutex::new(engine)))
    }

    /// Names the engine: two handles to one engine have the same id.
    pub fn id(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    pub fn same_engine(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Measures text leaves with real shaping; sizes are rounded up so a laid out box never wraps differently when painted.
pub struct TextMeasure {
    text: SharedText,
    theme: Arc<Theme>,
    /// The last token looked up: layout measures a text several times and neighbouring texts mostly share a token.
    last: RefCell<Option<(Option<Token>, Option<Arc<Typography>>)>>,
}

impl TextMeasure {
    pub fn new(text: SharedText, theme: impl Into<Arc<Theme>>) -> Self {
        Self {
            text,
            theme: theme.into(),
            last: RefCell::new(None),
        }
    }

    fn typography(&self, node: &Node) -> Option<Arc<Typography>> {
        let token = &node.style.typography;
        let mut last = self.last.borrow_mut();
        let known = last.as_ref().filter(|(known, _)| known == token);
        let mut typography = if let Some((_, typography)) = known {
            typography.clone()
        } else {
            let found = self.theme.typography_of(token.as_ref()).ok().map(Arc::new);
            *last = Some((token.clone(), found.clone()));
            found
        };
        let spans = &node.style.effects.text_spans;
        if let Some(whole) = typography.as_mut().filter(|_| !spans.is_empty()) {
            // The scene tells of a typography the theme has not.
            self.theme.set_parts(Arc::make_mut(whole), spans, drop);
        }
        typography
    }

    fn measure_text(
        &self,
        content: &str,
        typography: &Typography,
        (known_width, available): (Option<f32>, Available),
        placement: TextPlacement,
    ) -> Size<f32> {
        let (overflow, direction) = (placement.overflow, direction_of(placement));
        self.text.with(|engine| {
            let width_limit = match (known_width, available, overflow) {
                (Some(width), _, _) | (None, Available::Definite(width), _) => Some(width),
                (None, Available::MinContent, overflow) if overflow.wraps() => {
                    Some(engine.content_widths(content, typography, direction).min.ceil())
                }
                // A line that is cut or ends in an ellipsis gives way to its neighbours down to nothing.
                (None, Available::MinContent, _) => Some(0.0),
                (None, Available::MaxContent, _) => None,
            };
            let (width, height) = engine.measure(content, typography, width_limit, overflow, direction);
            // Whole-pixel advances leave only the letter spacing as a fraction, which Chrome keeps in its 1/64 px
            // layout units; a whole pixel more would move whatever is centered around the text.
            let whole = if painted(typography, direction).advances.is_fractional() {
                width.ceil()
            } else {
                (width * 64.0).ceil() / 64.0
            };
            // Lines that fit into 25.3 units are not 26 wide: that would reach out of the box.
            let width = width_limit.map_or(whole, |limit| whole.min(limit.max(width)));
            Size {
                width,
                height: height.ceil(),
            }
        })
    }
}

impl Measure for TextMeasure {
    fn measure(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> Size<f32> {
        let intrinsic = match (&node.kind, self.typography(node)) {
            (Primitive::Text(content), Some(typography)) => {
                let placement = node.style.effects.text.unwrap_or_default();
                self.measure_text(text_of(content), &typography, (known.width, available.width), placement)
            }
            (Primitive::Polyline(line), _) => {
                let (width, height) = line.extent();
                Size { width, height }
            }
            _ => Size::default(),
        };
        Size {
            width: known.width.unwrap_or(intrinsic.width),
            height: known.height.unwrap_or(intrinsic.height),
        }
    }

    fn measure_width(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> f32 {
        match (known.width, &node.kind, available.width) {
            (Some(width), _, _) => width,
            (None, Primitive::Text(content), Available::MinContent) => {
                let placement = node.style.effects.text.unwrap_or_default();
                match self.typography(node) {
                    // The widest line of a text broken at its narrowest width is that width.
                    Some(typography) if placement.overflow.wraps() => self.text.with(|engine| {
                        let widths = engine.content_widths(text_of(content), &typography, direction_of(placement));
                        widths.min.ceil()
                    }),
                    _ => 0.0,
                }
            }
            _ => self.measure(node, known, available).width,
        }
    }

    /// A line cut at its box (clipped or elided) reaches across the box at most and is one line tall whatever it
    /// says, so it is not shaped: a list of fixed rows lays out without shaping the rows nobody sees. A visible line
    /// reaches as far as it is long.
    fn measure_settled(&self, node: &Node, room: Size<f32>) -> Size<f32> {
        let placement = node.style.effects.text.unwrap_or_default();
        let (overflow, direction) = (placement.overflow, direction_of(placement));
        match (&node.kind, overflow, self.typography(node)) {
            (Primitive::Text(content), TextOverflow::Visible, Some(typography)) => {
                let (width, height) = self
                    .text
                    .with(|engine| engine.measure(text_of(content), &typography, None, overflow, direction));
                Size {
                    width: width.ceil(),
                    height: height.ceil(),
                }
            }
            (
                Primitive::Text(_),
                TextOverflow::Clip | TextOverflow::Ellipsis | TextOverflow::EllipsisMiddle,
                Some(typography),
            ) => Size {
                width: room.width,
                height: self
                    .text
                    .with(|engine| engine.measure("", &typography, None, overflow, WritingDirection::Ltr).1)
                    .ceil(),
            },
            _ => {
                let known = Size {
                    width: None,
                    height: None,
                };
                let available = Size {
                    width: Available::Definite(room.width),
                    height: Available::Definite(room.height),
                };
                self.measure(node, known, available)
            }
        }
    }

    fn answers_from_the_node(&self) -> bool {
        true
    }

    fn reads_available_height(&self) -> bool {
        false
    }
}

/// Layout hands a text over with the direction it inherits.
fn direction_of(placement: TextPlacement) -> WritingDirection {
    placement.direction.unwrap_or_default()
}

fn text_of(content: &TextContent) -> &str {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text,
        _ => "",
    }
}
