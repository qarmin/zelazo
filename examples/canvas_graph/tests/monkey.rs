//! Random input (`Harness::monkey`).

use zelazo_example_canvas_graph::Editor;
use zelazo_example_canvas_graph::graph::Graph;
use zelazo_test::Harness;

#[test]
fn random_input_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=3_u64 {
        let mut h = Harness::new(Editor::new(Graph::sample())).size(780, 600);
        assert_eq!(h.monkey(seed, 300), Ok(()));
    }
}
