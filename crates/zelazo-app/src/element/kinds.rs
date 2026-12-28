//! The kinds of elements an application makes itself: boxes, texts, media, lines and gradients.

use zelazo_ir::{ImageSource, Node, NodeKey, Polyline, Role, TextContent, Token};

use super::Element;

impl<Msg> Element<Msg> {
    pub fn new(key: impl Into<NodeKey>, role: Role) -> Self {
        Self::from_node(Node::new(key, role))
    }

    pub fn container(key: impl Into<NodeKey>) -> Self {
        Self::from_node(Node::container(key))
    }

    pub fn text(key: impl Into<NodeKey>, text: impl Into<TextContent>) -> Self {
        Self::from_node(Node::text(key, text))
    }

    /// An image the renderer finds in its assets under `source`; give it a size with `layout`. A mask (an `SvgSource`
    /// without `.colors()`, `ImageSource::mask`) takes the text color of its place, unless its style names another.
    pub fn image(key: impl Into<NodeKey>, source: impl Into<ImageSource>) -> Self {
        Self::from_node(Node::image(key, source))
    }

    pub fn video(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self::from_node(Node::video(key, source))
    }

    pub fn canvas(key: impl Into<NodeKey>, source: impl Into<String>) -> Self {
        Self::from_node(Node::canvas(key, source))
    }

    /// A line through `points` in this node's coordinates, `width` wide, in its foreground color (a theme token or a
    /// literal such as `#ff8000`): a series of a chart, an edge of a graph. One point is a dot.
    pub fn polyline(key: impl Into<NodeKey>, points: Vec<[f32; 2]>, width: f32) -> Self {
        Self::from_node(Node::polyline(key, points, width))
    }

    /// A line with dashes, square ends, or along an arc: `Polyline::new(points, 2.0).dashed(6.0, 4.0).butt()`,
    /// `Polyline::arc(centre, radius, start, sweep, width)`.
    pub fn line(key: impl Into<NodeKey>, line: Polyline) -> Self {
        Self::from_node(Node::line(key, line))
    }

    /// The box shading from `from` to `to` (color tokens or literals): left to right, or top to bottom.
    pub fn gradient(key: impl Into<NodeKey>, from: impl Into<Token>, to: impl Into<Token>, vertical: bool) -> Self {
        Self::from_node(Node::gradient(key, from, to, vertical))
    }

    /// The box shading through `stops` (two or more, evenly spaced) along `angle` degrees clockwise from left to right.
    pub fn gradient_through(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        Self::from_node(Node::gradient_through(key, stops, angle))
    }

    /// The box shading through `stops` (two or more, evenly spaced) from its centre out to its corners.
    pub fn radial_gradient(key: impl Into<NodeKey>, stops: Vec<Token>) -> Self {
        Self::from_node(Node::radial_gradient(key, stops))
    }

    /// The box shading through `stops` (two or more, evenly spaced) around its centre, clockwise from `angle`
    /// degrees (0 points right, 90 down): a color wheel, the dial of a gauge.
    pub fn conic_gradient(key: impl Into<NodeKey>, stops: Vec<Token>, angle: f32) -> Self {
        Self::from_node(Node::conic_gradient(key, stops, angle))
    }
}
