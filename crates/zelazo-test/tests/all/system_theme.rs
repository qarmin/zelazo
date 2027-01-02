//! An application that follows the system's dark mode setting switches between its light and dark theme as the
//! setting changes, until it fixes a theme of its own.

use zelazo_app::{App, Element, Task, ViewCx};
use zelazo_test::Harness;
use zelazo_theme::{Color, Scheme, TextScale, Theme, ThemeChoice};
use zelazo_widgets::button;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Follow,
    FollowAccent,
    Neon,
}

struct Themed;

impl App for Themed {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Follow => Task::follow_system_theme(Theme::light(), Theme::dark()),
            Msg::FollowAccent => {
                Task::set_theme_choice(ThemeChoice::system(Theme::light(), Theme::dark()).following_accent())
            }
            Msg::Neon => Task::set_theme(Theme::neon()),
        }
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        button(cx, "go", cx.theme().name.clone()).on_press(Msg::Follow)
    }
}

fn theme(h: &Harness<Themed>) -> String {
    h.runtime().theme().name.clone()
}

#[test]
fn a_followed_system_setting_picks_the_light_or_dark_theme_until_the_application_fixes_one() {
    let mut h = Harness::new(Themed).size(200, 100).theme(Theme::neon());
    h.set_system_scheme(Some(Scheme::Light));
    assert_eq!(theme(&h), "neon", "not followed yet");
    h.send(Msg::Follow);
    assert_eq!(theme(&h), "light");
    assert!(h.runtime().follows_system_theme());
    let light_fill = h.frame().unwrap().pixel(4, 4);
    h.set_system_scheme(Some(Scheme::Dark));
    assert_eq!(theme(&h), "dark");
    assert_ne!(
        h.frame().unwrap().pixel(4, 4),
        light_fill,
        "the window is painted again"
    );
    assert!(
        h.tree_json().unwrap().contains("\"dark\""),
        "the view is built again with it"
    );
    h.set_system_scheme(None);
    assert_eq!(theme(&h), "dark", "a system that says nothing gets the dark one");
    h.send(Msg::Neon);
    h.set_system_scheme(Some(Scheme::Light));
    assert_eq!(theme(&h), "neon", "a fixed theme stops following");
    assert!(!h.runtime().follows_system_theme());
    h.assert_clean();
}

fn body_size(h: &Harness<Themed>) -> (f32, f32) {
    let body = h.runtime().theme().typography.get("body").expect("a body type");
    (body.size, body.line_height)
}

#[test]
fn the_system_text_size_scales_every_theme_until_it_is_one_again_and_keeps_reduced_motion_apart() {
    let mut h = Harness::new(Themed).size(300, 100).theme(Theme::light());
    let (size, line) = body_size(&h);
    let height = h.rect("go-label").unwrap().height;
    h.set_text_scale(TextScale::new(1.5).unwrap());
    assert_eq!(body_size(&h), (size * 1.5, line * 1.5));
    let grown = h.rect("go-label").unwrap();
    assert!(grown.height > height, "the label grew: {grown:?} from {height}");
    h.set_reduced_motion(true);
    h.send(Msg::Neon);
    assert_eq!(theme(&h), "neon");
    let neon = Theme::neon().typography.get("body").cloned().expect("a body type");
    assert_eq!(
        body_size(&h),
        (neon.size * 1.5, neon.line_height * 1.5),
        "a theme set later too"
    );
    h.set_text_scale(TextScale::ONE);
    assert_eq!(body_size(&h), (neon.size, neon.line_height));
    assert_eq!(
        h.runtime().theme().motion.get("quick"),
        Some(&zelazo_theme::Motion::None),
        "motion stays reduced"
    );
    h.set_reduced_motion(false);
    assert_eq!(
        h.runtime().theme().motion.get("quick"),
        Theme::neon().motion.get("quick")
    );
    assert_eq!(TextScale::new(f32::NAN), None);
    assert_eq!(TextScale::new(0.1).map(TextScale::get), Some(TextScale::MIN));
    h.assert_clean();
}

struct Accented;

impl App for Accented {
    type Msg = ();

    fn update(&mut self, (): ()) -> Task<()> {
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<()> {
        let label = cx.system_accent().map_or("none".to_owned(), |color| format!("{color}"));
        button(cx, "accent", label).on_press(())
    }
}

#[test]
fn the_system_accent_color_reaches_the_view_and_builds_it_again_when_it_changes() {
    let mut h = Harness::new(Accented).size(300, 100);
    assert_eq!(h.runtime().system_accent(), None);
    assert!(h.tree_json().unwrap().contains("none"));
    h.set_system_accent(Some(Color::rgb(255, 0, 128)));
    assert_eq!(h.runtime().system_accent(), Some(Color::rgb(255, 0, 128)));
    assert!(h.tree_json().unwrap().contains("#ff0080"));
    h.set_system_accent(None);
    assert!(h.tree_json().unwrap().contains("none"));
    h.assert_clean();
}

#[test]
fn a_theme_that_follows_the_accent_takes_the_system_accent_and_keeps_following_the_scheme() {
    let mut h = Harness::new(Themed).size(200, 100).theme(Theme::neon());
    let seed = Color::rgb(255, 0, 128);
    h.set_system_accent(Some(seed));
    h.send(Msg::FollowAccent);
    h.set_system_scheme(Some(Scheme::Light));
    assert_eq!(theme(&h), "light");
    assert_eq!(h.runtime().theme().color.get("accent"), Some(&seed));
    h.set_system_scheme(Some(Scheme::Dark));
    assert_eq!(
        h.runtime().theme().color.get("accent"),
        Some(&seed),
        "the dark theme too"
    );
    let green = Color::rgb(0, 160, 60);
    h.set_system_accent(Some(green));
    assert_eq!(
        h.runtime().theme().color.get("accent"),
        Some(&green),
        "a changed accent"
    );
    h.set_system_accent(None);
    assert_eq!(
        h.runtime().theme().color.get("accent"),
        Theme::dark().color.get("accent"),
        "no accent: the theme as it was given"
    );
    h.send(Msg::Neon);
    h.set_system_accent(Some(seed));
    assert_ne!(
        h.runtime().theme().color.get("accent"),
        Some(&seed),
        "a fixed theme stops following"
    );
    h.assert_clean();
}

#[test]
fn a_followed_system_that_shows_high_contrast_gets_the_theme_for_it_without_the_accent() {
    let mut h = Harness::new(Themed).size(200, 100).theme(Theme::neon());
    h.set_high_contrast(true);
    assert_eq!(theme(&h), "neon", "not followed");
    h.set_system_scheme(Some(Scheme::Light));
    h.set_system_accent(Some(Color::rgb(255, 0, 128)));
    h.send(Msg::FollowAccent);
    assert_eq!(theme(&h), "high_contrast");
    let accent = |h: &Harness<Themed>| h.runtime().theme().color.get("accent").copied();
    assert_eq!(accent(&h), Theme::high_contrast().color.get("accent").copied());
    h.set_high_contrast(false);
    assert_eq!(theme(&h), "light");
    assert_eq!(accent(&h), Some(Color::rgb(255, 0, 128)), "it is followed again");
    h.set_high_contrast(true);
    h.set_system_scheme(Some(Scheme::Dark));
    assert_eq!(theme(&h), "high_contrast");
    h.assert_clean();
}
