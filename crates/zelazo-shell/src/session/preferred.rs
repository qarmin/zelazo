//! What the system says the user prefers, put into effect in every window.

use zelazo_app::App;

use super::Session;
use crate::preferences::{self, Preference};

impl<A: App> Session<A> {
    /// Takes over one setting of the system, unless a variable forces another.
    pub(crate) fn prefer(&mut self, preference: Preference) {
        match preference {
            Preference::Scheme(scheme) => self.harness_mut().set_system_scheme(scheme),
            Preference::Accent(accent) => self.harness_mut().set_system_accent(accent),
            Preference::HighContrast(on) if preferences::forced_high_contrast().is_none() => {
                self.harness_mut().set_high_contrast(on);
            }
            Preference::ReducedMotion(reduced) if preferences::forced_reduced_motion().is_none() => {
                self.harness_mut().set_reduced_motion(reduced);
            }
            Preference::TextScale(scale) if preferences::forced_text_scale().is_none() => {
                self.harness_mut().set_text_scale(scale);
            }
            Preference::CaretBlinks(blinks) if self.caret_follows_system => self.set_caret_steady(!blinks),
            Preference::CaretPeriod(half_period_ms) if self.caret_follows_system => {
                self.set_caret_blink_ms(half_period_ms);
            }
            Preference::DoubleClick(interval_ms) => self.set_double_click_ms(interval_ms),
            #[cfg(windows)]
            Preference::TypingHidesPointer(hides) => self.set_typing_hides_pointer(hides),
            Preference::HighContrast(_)
            | Preference::ReducedMotion(_)
            | Preference::TextScale(_)
            | Preference::CaretBlinks(_)
            | Preference::CaretPeriod(_) => {}
        }
    }

    /// How long after a press the next one on the same spot is still a double click.
    pub fn set_double_click_ms(&mut self, interval_ms: u64) {
        self.double_click_ms = interval_ms;
    }
}

#[cfg(test)]
mod tests {
    use zelazo_app::{Element, Task, ViewCx};
    use zelazo_protocol::Server;
    use zelazo_test::Harness;

    use super::*;

    struct Blank;

    impl App for Blank {
        type Msg = ();

        fn update(&mut self, (): ()) -> Task<()> {
            Task::none()
        }

        fn view(&self, _cx: &ViewCx) -> Element<()> {
            Element::container("page")
        }
    }

    fn session() -> Session<Blank> {
        Session::new(Server::new(Harness::new(Blank).size(100, 100)))
    }

    #[test]
    fn the_caret_follows_the_system_only_when_the_window_leaves_it_to_it() {
        let mut session = session();
        session.prefer(Preference::CaretBlinks(false));
        session.prefer(Preference::CaretPeriod(700));
        assert_eq!(
            (session.caret_blink(), session.blink_ms),
            (true, crate::blink::BLINK_MS),
            "the application chose"
        );
        session.caret_follows_system = true;
        session.prefer(Preference::CaretBlinks(false));
        session.prefer(Preference::CaretPeriod(700));
        assert_eq!((session.caret_blink(), session.blink_ms), (false, 700));
        session.prefer(Preference::CaretBlinks(true));
        assert!(session.caret_blink());
        session.set_caret_blink(false);
        session.prefer(Preference::CaretBlinks(true));
        assert!(!session.caret_blink(), "a client that compares pictures turned it off");
    }

    #[test]
    fn a_slow_double_click_counts_when_the_system_allows_the_time() {
        let mut session = session();
        session.prefer(Preference::DoubleClick(900));
        session.pointer_moved(5.0, 5.0);
        let mut click = |at_ms| {
            session.button(true, at_ms);
            session.button(false, at_ms);
            session.clicks.last_number()
        };
        assert_eq!([0, 800, 2000].map(&mut click), [Some(1), Some(2), Some(1)]);
    }
}
