//! The graph itself, without any view: nodes with positions, directed edges, and the curves edges are drawn as.

pub const NODE_WIDTH: f32 = 150.0;
pub const NODE_HEIGHT: f32 = 64.0;
/// Points an edge's curve is sampled into: enough to look smooth at any length on screen.
pub const CURVE_POINTS: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct GraphNode {
    pub id: u32,
    pub title: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    /// From the node with the first id to the node with the second.
    pub edges: Vec<(u32, u32)>,
    next_id: u32,
}

impl Graph {
    pub fn add(&mut self, title: impl Into<String>, x: f32, y: f32) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(GraphNode {
            id,
            title: title.into(),
            x,
            y,
        });
        id
    }

    pub fn node(&self, id: u32) -> Option<&GraphNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// Moves a node, keeping it inside `0..max` so it cannot be dragged out of reach.
    pub fn move_by(&mut self, id: u32, dx: f32, dy: f32, max: (f32, f32)) {
        if let Some(node) = self.nodes.iter_mut().find(|node| node.id == id) {
            node.x = (node.x + dx).clamp(0.0, (max.0 - NODE_WIDTH).max(0.0));
            node.y = (node.y + dy).clamp(0.0, (max.1 - NODE_HEIGHT).max(0.0));
        }
    }

    /// Adds an edge; a loop onto the same node and a second copy of an edge are left out. Returns whether it was added.
    pub fn connect(&mut self, from: u32, to: u32) -> bool {
        let fresh =
            from != to && !self.edges.contains(&(from, to)) && self.node(from).is_some() && self.node(to).is_some();
        if fresh {
            self.edges.push((from, to));
        }
        fresh
    }

    /// Removes a node and every edge that touches it.
    pub fn remove(&mut self, id: u32) {
        self.nodes.retain(|node| node.id != id);
        self.edges.retain(|&(from, to)| from != id && to != id);
    }

    /// The curve of an edge: out of the right middle of `from`, into the left middle of `to`.
    pub fn curve(&self, from: u32, to: u32) -> Option<Vec<[f32; 2]>> {
        let (a, b) = (self.node(from)?, self.node(to)?);
        let start = [a.x + NODE_WIDTH, a.y + NODE_HEIGHT / 2.0];
        let end = [b.x, b.y + NODE_HEIGHT / 2.0];
        let pull = ((end[0] - start[0]).abs() / 2.0).max(40.0);
        let (c1, c2) = ([start[0] + pull, start[1]], [end[0] - pull, end[1]]);
        Some(
            (0..CURVE_POINTS)
                .map(|step| {
                    let t = step as f32 / (CURVE_POINTS - 1) as f32;
                    let u = 1.0 - t;
                    let mix = |a: f32, b: f32, c: f32, d: f32| {
                        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                    };
                    [mix(start[0], c1[0], c2[0], end[0]), mix(start[1], c1[1], c2[1], end[1])]
                })
                .collect(),
        )
    }

    /// A small pipeline to start from.
    pub fn sample() -> Self {
        let mut graph = Self::default();
        let camera = graph.add("Camera", 30.0, 60.0);
        let decode = graph.add("Decode MJPEG", 250.0, 30.0);
        let detect = graph.add("Detect motion", 250.0, 170.0);
        let wall = graph.add("Camera wall", 480.0, 60.0);
        let alert = graph.add("Alert", 480.0, 220.0);
        for (from, to) in [(camera, decode), (decode, wall), (camera, detect), (detect, alert)] {
            graph.connect(from, to);
        }
        graph
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_skip_loops_and_copies_and_go_with_their_nodes() {
        let mut graph = Graph::sample();
        assert_eq!(graph.edges.len(), 4);
        assert!(!graph.connect(0, 0) && !graph.connect(0, 1));
        assert!(graph.connect(4, 0));
        graph.remove(0);
        assert_eq!(graph.edges, [(1, 3), (2, 4)]);
    }

    #[test]
    fn a_curve_starts_and_ends_at_the_ports_and_nodes_stay_in_the_canvas() {
        let mut graph = Graph::sample();
        let curve = graph.curve(0, 1).unwrap();
        assert_eq!(curve.len(), CURVE_POINTS);
        assert_eq!(curve[0], [30.0 + NODE_WIDTH, 60.0 + NODE_HEIGHT / 2.0]);
        assert_eq!(*curve.last().unwrap(), [250.0, 30.0 + NODE_HEIGHT / 2.0]);
        graph.move_by(0, -500.0, 10_000.0, (700.0, 400.0));
        assert_eq!((graph.nodes[0].x, graph.nodes[0].y), (0.0, 400.0 - NODE_HEIGHT));
    }
}
