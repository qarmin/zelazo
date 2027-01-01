//! Where the main window is when it is neither maximized nor full screen, for the next start (`WindowPlacement`), and
//! whether a place saved by an earlier start is still on a monitor.

use web_time::{Duration, Instant};
use winit::{monitor::MonitorHandle, window::Window};
use zelazo_app::{App, WindowPlacement};
use zelazo_ir::WindowId;

use super::Handler;

/// Changes closer together than this are one move: a window manager moves and resizes a window it maximizes before it
/// says that the window is maximized.
const ONE_MOVE: Duration = Duration::from_millis(500);

/// So much of the top of a window, in units of layout, has to be on a monitor for the user to get hold of it.
const GRIP: (f64, f64) = (48.0, 24.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    size: (u32, u32),
    position: Option<(i32, i32)>,
}

/// The place a window goes back to when it stops filling its monitor.
#[derive(Debug, Default)]
pub(super) struct PlaceFollower {
    place: Option<Place>,
    /// The place before the last move began, and when the last change of that move came.
    before: Option<(Place, Instant)>,
    filling: bool,
}

impl PlaceFollower {
    /// `filling`: the window is maximized or full screen, so `seen` is the monitor's place and not its own.
    fn see(&mut self, seen: Place, filling: bool, now: Instant) {
        if filling {
            // The manager may have said why only after its move, with no event for it: then the place taken for the
            // window's own is the one it fills.
            if !self.filling
                && let Some((before, changed)) = self.before.take()
                && (self.place == Some(seen) || now.duration_since(changed) < ONE_MOVE)
            {
                self.place = Some(before);
            }
            self.filling = true;
            return;
        }
        self.filling = false;
        let Some(place) = self.place.replace(seen).filter(|place| *place != seen) else {
            return;
        };
        let begun = self
            .before
            .filter(|(_, changed)| now.duration_since(*changed) < ONE_MOVE);
        self.before = Some((begun.map_or(place, |(before, _)| before), now));
    }
}

fn seen(window: &Window, scale: f64) -> Option<Place> {
    let size = window.inner_size();
    // Windows puts a minimized window far off the desktop.
    if size.width == 0 || size.height == 0 || (cfg!(windows) && window.is_minimized() == Some(true)) {
        return None;
    }
    let size = size.to_logical::<u32>(scale);
    let position = window.outer_position().ok().map(|at| at.to_logical::<i32>(scale));
    Some(Place {
        size: (size.width, size.height),
        position: position.map(|at| (at.x, at.y)),
    })
}

/// On X11 winit goes on saying that a window is full screen after the window manager took it out of it (`docs/EXTERNAL_DEPS.md`, winit), so
/// there the size decides; elsewhere winit is believed.
fn fills_a_monitor(window: &Window) -> bool {
    let x11 = crate::platform::WINDOW_ON_X11.load(std::sync::atomic::Ordering::Relaxed);
    let size = window.inner_size();
    !x11 || window.available_monitors().any(|monitor| monitor.size() == size)
}

impl<A: App> Handler<A> {
    /// Reads where the window is and whether it fills its monitor, after it moved, was resized or is about to close.
    pub(super) fn follow_placement(&mut self) {
        let Some(gfx) = self.gfx.as_ref().filter(|_| self.place_id == WindowId::MAIN) else {
            return;
        };
        let window = &gfx.window;
        let scale = if self.options.unscaled {
            1.0
        } else {
            window.scale_factor()
        };
        let Some(seen) = seen(window, scale) else {
            return;
        };
        let maximized = window.is_maximized();
        let fullscreen = window.fullscreen().is_some() && fills_a_monitor(window);
        if self.fullscreen && !fullscreen && window.fullscreen().is_some() {
            // Winit would take the next wish for full screen for what is so already.
            window.set_fullscreen(None);
        }
        self.fullscreen = fullscreen;
        self.session.harness_mut().set_window_filling(maximized, fullscreen);
        self.place
            .see(seen, maximized || window.fullscreen().is_some(), Instant::now());
        let place = self.place.place.unwrap_or(seen);
        self.session.harness_mut().set_window_placement(WindowPlacement {
            width: place.size.0,
            height: place.size.1,
            position: place.position,
            maximized,
        });
    }
}

/// A monitor on the desktop, in pixels.
#[derive(Clone, Copy, Debug)]
pub(super) struct Screen {
    origin: (i32, i32),
    size: (u32, u32),
    scale: f64,
}

impl Screen {
    pub(super) fn of(monitor: &MonitorHandle) -> Self {
        let (origin, size) = (monitor.position(), monitor.size());
        Self {
            origin: (origin.x, origin.y),
            size: (size.width, size.height),
            scale: monitor.scale_factor(),
        }
    }

    fn shows_grip(&self, (x, y): (i32, i32), width: u32, unscaled: bool) -> bool {
        let scale = if unscaled { 1.0 } else { self.scale };
        let (left, top) = (f64::from(x) * scale, f64::from(y) * scale);
        let (screen_left, screen_top) = (f64::from(self.origin.0), f64::from(self.origin.1));
        let screen_right = screen_left + f64::from(self.size.0);
        let screen_bottom = screen_top + f64::from(self.size.1);
        let shown = (left + f64::from(width) * scale).min(screen_right) - left.max(screen_left);
        let grip = GRIP.0.min(f64::from(width)) * scale;
        shown >= grip && top + GRIP.1 * scale > screen_top && top + GRIP.1 * scale <= screen_bottom
    }
}

/// `position`, unless a window of that width would open there out of sight: its monitor was unplugged since the
/// place was saved. A system that lists no monitors is believed.
pub(super) fn in_sight(
    position: Option<(i32, i32)>,
    width: u32,
    unscaled: bool,
    screens: &[Screen],
) -> Option<(i32, i32)> {
    position.filter(|&at| screens.is_empty() || screens.iter().any(|screen| screen.shows_grip(at, width, unscaled)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: i32, width: u32) -> Place {
        Place {
            size: (width, 500),
            position: Some((x, 40)),
        }
    }

    #[test]
    fn a_window_that_was_maximized_goes_back_to_where_it_was_before() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut follower = PlaceFollower::default();
        follower.see(place(10, 800), false, at(0));
        follower.see(place(300, 800), false, at(2_000));
        // The manager moves and resizes it, and only then says why.
        follower.see(place(0, 800), false, at(5_000));
        follower.see(place(0, 1920), false, at(5_010));
        follower.see(place(0, 1920), true, at(5_020));
        assert_eq!(follower.place, Some(place(300, 800)));
        follower.see(place(0, 1920), true, at(9_000));
        assert_eq!(follower.place, Some(place(300, 800)));
        follower.see(place(300, 800), false, at(9_100));
        follower.see(place(310, 800), false, at(12_000));
        assert_eq!(follower.place, Some(place(310, 800)));
    }

    #[test]
    fn a_maximized_state_noticed_only_when_the_window_closes_does_not_pass_for_its_own_place() {
        let start = Instant::now();
        let mut follower = PlaceFollower::default();
        follower.see(place(300, 800), false, start);
        follower.see(place(0, 800), false, start + Duration::from_secs(5));
        follower.see(place(0, 1920), false, start + Duration::from_millis(5_030));
        follower.see(place(0, 1920), true, start + Duration::from_secs(60));
        assert_eq!(follower.place, Some(place(300, 800)));
    }

    #[test]
    fn a_window_maximized_long_after_its_last_move_keeps_that_place() {
        let start = Instant::now();
        let mut follower = PlaceFollower::default();
        follower.see(place(10, 800), false, start);
        follower.see(place(300, 700), false, start + Duration::from_secs(1));
        follower.see(place(0, 1920), true, start + Duration::from_secs(9));
        assert_eq!(follower.place, Some(place(300, 700)));
    }

    #[test]
    fn a_place_on_a_monitor_that_is_gone_is_left_out() {
        let laptop = Screen {
            origin: (0, 0),
            size: (1920, 1080),
            scale: 1.0,
        };
        let right = Screen {
            origin: (1920, 0),
            size: (3840, 2160),
            scale: 2.0,
        };
        let on = |at, screens: &[Screen]| in_sight(Some(at), 800, false, screens).is_some();
        assert!(on((100, 100), &[laptop]));
        assert!(on((-700, 100), &[laptop]), "a corner of it shows");
        assert!(!on((-790, 100), &[laptop]));
        assert!(!on((100, 1070), &[laptop]), "its title bar is below the screen");
        assert!(!on((100, -100), &[laptop]), "its title bar is above the screen");
        assert!(
            on((1000, 100), &[laptop, right]),
            "2000 pixels across at twice the scale"
        );
        assert!(!on((2000, 100), &[laptop]));
        assert!(on((2000, 100), &[]));
        assert_eq!(in_sight(None, 800, false, &[laptop]), None);
    }
}
