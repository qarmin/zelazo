use crate::node::Node;

impl Node {
    /// Every node of the tree in pre-order, the order layouts and scenes index nodes by; `expected` is how many
    /// there probably are.
    pub fn preorder(&self, expected: usize) -> Vec<&Self> {
        let mut nodes: Vec<&Self> = Vec::with_capacity(expected);
        let mut stack: Vec<std::slice::Iter<'_, Self>> = Vec::new();
        nodes.push(self);
        stack.push(self.children.iter());
        while let Some(siblings) = stack.last_mut() {
            match siblings.next() {
                Some(node) => {
                    nodes.push(node);
                    if !node.children.is_empty() {
                        stack.push(node.children.iter());
                    }
                }
                None => {
                    stack.pop();
                }
            }
        }
        nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preorder_is_the_order_of_visit() {
        let tree = Node::container("root").with_children([
            Node::container("a").with_children([Node::text("a1", "x"), Node::container("a2")]),
            Node::text("b", "y"),
            Node::container("c").child(Node::container("c1").child(Node::text("c11", "z"))),
        ]);
        let mut visited = Vec::new();
        tree.visit_indexed(|node, _| visited.push(node.key.as_str()));
        let listed: Vec<&str> = tree.preorder(0).into_iter().map(|node| node.key.as_str()).collect();
        assert_eq!(listed, visited);
        assert_eq!(listed, ["root", "a", "a1", "a2", "b", "c", "c1", "c11"]);
    }
}
