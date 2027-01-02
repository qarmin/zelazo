//! Where the main button went down and up, over all surfaces of the application.

/// The buttons of sctk-adwaita's title bar, in logical pixels: how far the first is from the edge, how wide each is with
/// the gap after it, and that gap.
const MARGIN: f64 = 5.0;
const STEP: f64 = 37.0;
const GAP: f64 = 13.0;
/// A release and the wish to close it brings are handled together; a later wish is of the keyboard or the compositor.
const SAME_MOMENT_MS: u32 = 1000;

/// The address of a `wl_surface`.
pub(super) type Surface = usize;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    surface: Surface,
    x: f64,
}

#[derive(Clone, Copy, Debug)]
struct Click {
    from: Spot,
    to: Spot,
    at_ms: u32,
}

#[derive(Debug, Default)]
pub(super) struct Clicks {
    pointer: Option<Spot>,
    pressed: Option<Spot>,
    last: Option<Click>,
    /// The surface of the last press, when it was let go over another one.
    pub(super) lost: Option<Surface>,
}

impl Clicks {
    pub(super) fn entered(&mut self, surface: Surface, x: f64) {
        self.pointer = Some(Spot { surface, x });
    }

    pub(super) fn moved(&mut self, x: f64) {
        if let Some(spot) = &mut self.pointer {
            spot.x = x;
        }
    }

    pub(super) fn left(&mut self) {
        self.pointer = None;
    }

    pub(super) fn button(&mut self, down: bool, at_ms: u32) {
        if down {
            self.pressed = self.pointer;
            return;
        }
        if let (Some(from), Some(to)) = (self.pressed.take(), self.pointer) {
            self.last = Some(Click { from, to, at_ms });
            if from.surface != to.surface {
                self.lost = Some(from.surface);
            }
        }
    }

    /// Whether the last release was just now and not on the button of the title bar, `width` wide, that was pressed.
    pub(super) fn is_stray(&self, width: f64, now_ms: u32) -> bool {
        self.last.is_some_and(|Click { from, to, at_ms }| {
            now_ms.wrapping_sub(at_ms) < SAME_MOMENT_MS
                && (from.surface != to.surface || place_of(from.x, width) != place_of(to.x, width))
        })
    }
}

/// Which button is at `x`, counted from the nearer edge; the gaps are shared between their neighbours.
fn place_of(x: f64, width: f64) -> (bool, i32) {
    // Only this title bar has its buttons at known places; in the plain one a press anywhere on it counts.
    if !cfg!(feature = "wayland-csd") {
        return (false, 0);
    }
    let right = x > width / 2.0;
    let from_edge = if right { width - x } else { x };
    (right, ((from_edge - MARGIN + GAP / 2.0) / STEP).floor() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTENT: Surface = 1;
    const TITLE: Surface = 2;
    const WIDTH: f64 = 800.0;
    const CLOSE: f64 = WIDTH - 17.0;
    const MAXIMIZE: f64 = CLOSE - STEP;

    fn click(from: (Surface, f64), to: (Surface, f64)) -> Clicks {
        let mut clicks = Clicks::default();
        clicks.entered(from.0, from.1);
        clicks.button(true, 5000);
        if from.0 == to.0 {
            clicks.moved(to.1);
        } else {
            clicks.left();
            clicks.entered(to.0, to.1);
        }
        clicks.button(false, 5100);
        clicks
    }

    #[test]
    fn a_click_on_close_counts_also_when_the_hand_slips_within_the_button() {
        for (from, to) in [(0.0, 0.0), (-11.5, 11.5), (11.5, -11.5)] {
            let clicks = click((TITLE, CLOSE + from), (TITLE, CLOSE + to));
            assert!(!clicks.is_stray(WIDTH, 5101), "{from} {to}");
            assert_eq!(clicks.lost, None);
        }
    }

    #[test]
    fn a_press_in_the_content_let_go_over_the_title_bar_is_stray_and_lost() {
        let clicks = click((CONTENT, CLOSE), (TITLE, CLOSE));
        assert!(clicks.is_stray(WIDTH, 5101));
        assert_eq!(clicks.lost, Some(CONTENT));
    }

    #[cfg(feature = "wayland-csd")]
    #[test]
    fn a_press_on_another_button_or_on_the_title_is_stray() {
        for from in [MAXIMIZE, MAXIMIZE + 11.5, WIDTH / 2.0, 17.0] {
            assert!(
                click((TITLE, from), (TITLE, CLOSE - 11.5)).is_stray(WIDTH, 5101),
                "{from}"
            );
        }
    }

    #[test]
    fn a_wish_to_close_long_after_the_release_is_not_of_it() {
        let clicks = click((CONTENT, 10.0), (TITLE, CLOSE));
        assert!(!clicks.is_stray(WIDTH, 5100 + SAME_MOMENT_MS));
        // Another clock than ours: no wish is refused for it.
        assert!(!clicks.is_stray(WIDTH, 4000));
    }

    #[test]
    fn a_release_whose_press_was_not_seen_says_nothing() {
        let mut clicks = Clicks::default();
        clicks.entered(TITLE, CLOSE);
        clicks.button(false, 5000);
        assert!(!clicks.is_stray(WIDTH, 5001));
        assert_eq!(clicks.lost, None);
    }
}
