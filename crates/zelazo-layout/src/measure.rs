use zelazo_ir::{Node, Primitive, Size, TextContent};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Available {
    Definite(f32),
    MinContent,
    MaxContent,
}

/// Intrinsic size of a leaf node; the text crate implements it with real shaping, tests use [`EstimateMeasure`].
pub trait Measure {
    fn measure(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> Size<f32>;

    /// The width `measure` gives, asked for where layout reads nothing else: a text can answer without breaking lines.
    fn measure_width(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> f32 {
        self.measure(node, known, available).width
    }

    /// What a leaf reaches whose box is already settled at `room`: layout then reads only how far the answer goes
    /// beyond the box, so a measure may skip work that would only tell how much room within it the content leaves.
    fn measure_settled(&self, node: &Node, room: Size<f32>) -> Size<f32> {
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

    /// Whether every answer comes from the node and the question alone (and from what the `epoch` of a frame stands
    /// for). A leaf other than a text that did not change then keeps its answers, and one that changed is solved
    /// again only when it answers a question asked before otherwise. A measure that reads anything else, such as
    /// the size of a picture decoded later, says `false`, and every such leaf is measured again each frame.
    fn answers_from_the_node(&self) -> bool {
        false
    }

    /// Whether `measure` and `measure_width` read the height available: a leaf asked about several heights is then
    /// measured once when they do not.
    fn reads_available_height(&self) -> bool {
        true
    }
}

/// Fixed-pitch estimate: every character is `char_width` wide, every line `line_height` tall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EstimateMeasure {
    pub char_width: f32,
    pub line_height: f32,
}

impl Default for EstimateMeasure {
    fn default() -> Self {
        Self {
            char_width: 8.0,
            line_height: 16.0,
        }
    }
}

impl Measure for EstimateMeasure {
    fn measure(&self, node: &Node, known: Size<Option<f32>>, available: Size<Available>) -> Size<f32> {
        let intrinsic = match &node.kind {
            Primitive::Text(content) => {
                let width_limit = known.width.map_or(available.width, Available::Definite);
                self.measure_text(text_of(content), width_limit)
            }
            Primitive::Polyline(line) => {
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

    fn answers_from_the_node(&self) -> bool {
        true
    }

    fn reads_available_height(&self) -> bool {
        false
    }
}

impl EstimateMeasure {
    fn measure_text(self, text: &str, available: Available) -> Size<f32> {
        let max_chars = match available {
            Available::Definite(width) => Some(((width / self.char_width).floor().max(1.0)) as usize),
            Available::MinContent => Some(1),
            Available::MaxContent => None,
        };
        let (lines, widest) = text
            .split('\n')
            .map(|paragraph| wrap(paragraph, max_chars))
            .fold((0, 0), |(lines, widest), (l, w)| (lines + l, widest.max(w)));
        Size {
            width: widest as f32 * self.char_width,
            height: lines as f32 * self.line_height,
        }
    }
}

fn text_of(content: &TextContent) -> &str {
    match content {
        TextContent::Literal(text) | TextContent::Message(text) => text,
        _ => "",
    }
}

/// Greedy word wrap on character counts; returns the number of lines and the widest line in characters.
fn wrap(paragraph: &str, max_chars: Option<usize>) -> (usize, usize) {
    let mut lines = 0;
    let mut widest = 0;
    let mut current = 0;
    for word in paragraph.split_whitespace() {
        let length = word.chars().count();
        match max_chars {
            Some(max) if current > 0 && current + 1 + length > max => {
                lines += 1;
                widest = widest.max(current);
                current = length;
            }
            _ if current > 0 => current += 1 + length,
            _ => current = length,
        }
    }
    if current > 0 {
        lines += 1;
        widest = widest.max(current);
    }
    (lines, widest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(text: &str, known_width: Option<f32>, available: Available) -> Size<f32> {
        let node = Node::text("t", text);
        let known = Size {
            width: known_width,
            height: None,
        };
        EstimateMeasure::default().measure(
            &node,
            known,
            Size {
                width: available,
                height: Available::MaxContent,
            },
        )
    }

    #[test]
    fn single_line_uses_char_width_and_line_height() {
        assert_eq!(
            measure("hello", None, Available::MaxContent),
            Size {
                width: 40.0,
                height: 16.0
            }
        );
        assert_eq!(
            measure("", None, Available::MaxContent),
            Size {
                width: 0.0,
                height: 0.0
            }
        );
    }

    #[test]
    fn wraps_greedily_at_the_available_width() {
        let wrapped = measure("aaa bbb ccc", None, Available::Definite(64.0));
        assert_eq!(
            wrapped,
            Size {
                width: 56.0,
                height: 32.0
            }
        );
        assert_eq!(
            measure("aaa bbb ccc", Some(24.0), Available::MaxContent),
            Size {
                width: 24.0,
                height: 48.0
            }
        );
    }

    #[test]
    fn min_content_is_the_longest_word_stacked() {
        assert_eq!(
            measure("ab cdef g", None, Available::MinContent),
            Size {
                width: 32.0,
                height: 48.0
            }
        );
    }

    #[test]
    fn explicit_newlines_always_break() {
        assert_eq!(
            measure("ab\ncd", None, Available::MaxContent),
            Size {
                width: 16.0,
                height: 32.0
            }
        );
    }

    #[test]
    fn media_have_no_intrinsic_size_unless_known() {
        let image = Node::container("i").role(zelazo_ir::Role::Image);
        let measure = EstimateMeasure::default();
        let none = Size {
            width: None,
            height: None,
        };
        let any = Size {
            width: Available::MaxContent,
            height: Available::MaxContent,
        };
        assert_eq!(
            measure.measure(&image, none, any),
            Size {
                width: 0.0,
                height: 0.0
            }
        );
        assert_eq!(
            measure
                .measure(
                    &image,
                    Size {
                        width: Some(5.0),
                        height: None
                    },
                    any
                )
                .width,
            5.0
        );
    }
}
