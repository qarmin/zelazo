//! The application the README shows is `examples/counter.rs`, which is built and tested.

const README: &str = include_str!("../../../README.md");
const COUNTER: &str = include_str!("../examples/counter.rs");

#[test]
fn the_readme_shows_the_counter_as_it_is() {
    let shown = README
        .split_once("```rust\n")
        .and_then(|(_, rest)| rest.split_once("```\n"))
        .map(|(code, _)| code);
    assert_eq!(
        shown,
        Some(COUNTER),
        "copy crates/zelazo/examples/counter.rs into README.md"
    );
}
