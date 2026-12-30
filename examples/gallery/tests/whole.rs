//! Every gallery page looked over whole in every built-in theme: lints, what a clip cuts at the side, every combo list
//! open, and with larger text, a smaller window and longer texts.

use zelazo_example_gallery::{Msg, PAGES, still};
use zelazo_test::{DesignRules, Harness, ScreenCheck, check_screen, check_screen_fit};
use zelazo_theme::Theme;

const SPECIMEN_PAGES: [&str; 1] = ["States"];
const DELIBERATE_CLIP: &str = "text-clip";

#[test]
fn every_page_is_whole_in_every_built_in_theme() {
    let mut whole = ScreenCheck::default();
    for theme in zelazo_theme::Builtin::ALL.iter().map(|which| Theme::builtin(*which)) {
        for (page, title) in PAGES.iter().enumerate() {
            let what = format!("{} {title}", theme.name);
            let build = || {
                let mut h = Harness::new(still()).size(860, 620).theme(theme.clone());
                h.send(Msg::Page(page));
                h
            };
            // The States cells are fixed-size specimens, so they are not tried with longer texts.
            if SPECIMEN_PAGES.contains(title) {
                whole.append(check_screen(&what, &DesignRules::desktop(), build));
            } else {
                whole.append(check_screen_fit(&what, &DesignRules::desktop(), build));
            }
        }
    }
    whole.problems.retain(|problem| !problem.contains(DELIBERATE_CLIP));
    whole.assert_whole();
}
