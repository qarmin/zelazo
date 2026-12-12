//! Random input on every page (`Harness::monkey`).

use zelazo_example_gallery::{Gallery, Msg, PAGES, still};
use zelazo_test::Harness;

#[test]
fn random_input_never_gives_a_frame_that_differs_from_one_made_from_scratch() {
    for seed in 1..=4_u64 {
        let mut h: Harness<Gallery> = Harness::new(still()).size(860, 620);
        for page in 0..PAGES.len() {
            h.send(Msg::Page(page));
            assert_eq!(h.monkey(seed * 100 + page as u64, 120), Ok(()), "page {page}");
        }
    }
}
